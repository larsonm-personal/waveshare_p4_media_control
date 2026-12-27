#include "player_view.h"
#include <cmath>
#include <utility>

namespace sim {
namespace {
using Json = nlohmann::json;

std::string flag(const Json& item, const char* key) {
    auto value = item.find(key);
    if (value == item.end() || !value->is_boolean())
        return "--";
    return *value == true ? "Yes" : "No";
}

std::string orDash(const std::string& value) {
    return value.empty() ? "--" : value;
}

std::string playerState(const Json& media) {
    const auto state = reportText(media, "state");
    if (state == "PLAYING")
        return "Playing";
    if (state == "PAUSED")
        return "Paused";
    if (state == "BUFFERING")
        return "Buffering";
    if (state == "IDLE")
        return "Idle";
    if (state == "STOPPED")
        return "Stopped";
    if (state == "STANDBY")
        return "Standby";
    if (state == "UNKNOWN")
        return "Unknown state";
    return "No media report";
}

std::string clockText(const Json& milliseconds) {
    if (!milliseconds.is_number_unsigned())
        return "--";
    const auto seconds = milliseconds.get<puck::Millis>() / 1000;
    return std::to_string(seconds / 60) + (seconds % 60 < 10 ? ":0" : ":") + std::to_string(seconds % 60);
}

puck::PlayerReport playerReport(const Json& line, PlayerKind kind, puck::Millis sampled) {
    puck::PlayerReport report;
    auto& clock = report.clock;
    clock.sampledAt = sampled;
    report.readMs = line.value("read_ms", puck::Millis{0});
    const bool cast = kind == PlayerKind::cast;
    report.hdmiInactive =
        cast && (line.value("active_input", Json{}) == false || line.value("hdmi_standby", Json{}) == true);
    const auto media = line.find("playback");
    if (media == line.end())
        return report;
    const auto state = reportText(*media, "state");
    if (state != "PLAYING" && state != "PAUSED" && state != "BUFFERING")
        return report;
    report.status = playerState(*media);
    clock.playing = state == "PLAYING";
    if (cast) {
        const auto type = reportText(*media, "content_type");
        const auto codecs = reportText(*media, "codecs");
        report.audioOnly = type.rfind("audio/", 0) == 0;
        if (!codecs.empty() || !type.empty())
            report.format = "Cast  " + (codecs.empty() ? type : codecs);
    }
    const auto position = media->value("position_ms", Json{});
    const auto duration = media->value("duration_ms", Json{});
    if (reportText(*media, "stream_type") == "LIVE") {
        report.notice = "Live";
    } else if (position.is_number_unsigned() && duration.is_number_unsigned() && duration > 0 &&
               position <= duration) {
        clock.position = position.get<puck::Millis>();
        clock.duration = duration.get<puck::Millis>();
        const auto rate = media->value("rate", Json{});
        if (rate.is_number() && rate > 0)
            report.rate = rate.get<double>();
    } else if (!cast && position.is_number_unsigned()) {
        report.notice = clockText(position);
    }
    return report;
}

void showTimes(Dashboard& d, const Json& media) {
    auto& f = d.face;
    const auto position = media.value("position_ms", Json{});
    const auto duration = media.value("duration_ms", Json{});
    d.rows[1].value = clockText(position);
    d.rows[2].value = clockText(duration);
    if (f.progress >= 0) {
        d.rows[3].value = clockText(duration.get<puck::Millis>() - position.get<puck::Millis>());
        f.detail = d.rows[1].value + "  /  " + d.rows[2].value;
    } else if (position.is_number_unsigned()) {
        f.detail = "Elapsed time";
        d.note = "Duration unknown";
    }
}
} // namespace

void PlayerView::feed(std::string_view bytes, puck::Millis now) {
    reports.feed(bytes, now, [&](Json line, puck::Millis started) {
        // A previous reader can have data queued even after switching away and back.
        if (session_ && (!line.is_object() || line.value("session", Json{}) != session_))
            return;
        if (session_ && line.value("stopped", Json{}) == true) {
            finish();
            return;
        }
        if (!line.is_object() || (line.contains("read_ms") && !line["read_ms"].is_number_unsigned()))
            line = Json{{"unavailable", true}};
        playback = playerReport(line, kind_, started);
        latest = std::move(line);
    });
}

std::string PlayerView::appId() const {
    return reportText(latest, "cast_app_id");
}

Dashboard PlayerView::snapshot(puck::Millis now, const puck::Settings& settings) const {
    Dashboard d;
    auto& f = d.face;
    f.settings = settings;
    f.view = puck::View::playback;
    const bool demo = latest.is_object() && latest.value("demo", false);
    if (isDisc() || isHeos()) {
        const std::string label = isDisc() ? "DISC" : "HEOS";
        f.observer = label + (demo ? " DEMO" : " DIRECT");
        d.rows = {PanelRow{"Player", isDisc() ? "Panasonic" : "--"},
                  {"Elapsed", "--"},
                  {"Duration", "--"},
                  {"Remaining", "--"}};
    } else {
        f.observer = demo ? "CAST DEMO" : "CAST DIRECT";
        d.rows = {
            PanelRow{"Cast app", "--"}, {"HDMI active", "--"}, {"Standby", "--"}, {"Player level", "--"}};
    }
    if (stopped || latest.is_null() || latest.value("unavailable", false) || !playback.fresh(now)) {
        d.status = stopped                              ? "Reader stopped"
                   : latest.is_null()                   ? "Connecting"
                   : latest.value("unavailable", false) ? name() + " unavailable"
                                                        : "Reading expired";
        d.note = stopped ? "Restart the viewer to retry" : "Waiting for the player";
        f.source = d.status;
        f.warning = stopped || !latest.is_null();
        return d;
    }

    d.connected = true;
    const auto media = latest.value("playback", Json{});
    f.source = d.status = playerState(media);
    const bool hasTrack = !playback.status.empty();
    if (hasTrack) {
        playback.showClock(f, now);
        f.notice = playback.notice;
    }
    if (isDisc()) {
        d.note = reportText(media, "state") == "STOPPED" ? "Menu or no disc possible" : "Disc player only";
        if (hasTrack)
            showTimes(d, media);
        return d;
    }
    if (isHeos()) {
        d.rows[0].value = orDash(reportText(media, "model"));
        if (!hasTrack)
            return d;
        showTimes(d, media);
        const auto source = media.value("source_id", Json{});
        const auto type = reportText(media, "media_type");
        const auto title = reportText(media, "title");
        const auto artist = reportText(media, "artist");
        if (!title.empty())
            f.detail = title;
        if (settings.showAudio)
            f.audio = artist.empty() ? type : artist;
        d.extraRows = {PanelRow{"Media type", orDash(type)},
                       {"Source ID", source.is_number_integer() ? source.dump() : "--"},
                       {"Title", orDash(title)},
                       {"Artist", orDash(artist)}};
        if (d.note.empty())
            d.note = f.progress < 0 ? "No timing reported" : "HEOS playback";
        return d;
    }

    d.rows[0].value = orDash(appId());
    d.rows[1].value = flag(latest, "active_input");
    d.rows[2].value = flag(latest, "hdmi_standby");
    const auto level = latest.value("volume_level", Json{});
    if (level.is_number() && level >= 0 && level <= 1)
        d.rows[3].value = std::to_string(std::lround(level.get<double>() * 100)) + "%";
    f.detail = reportText(media, "title");
    const auto type = reportText(media, "content_type");
    const auto codecs = reportText(media, "codecs");
    // A video stream can report both codecs in one string. Keep the pair together.
    if (type.rfind("audio/", 0) == 0 ? settings.showAudio : settings.showVideo) {
        f.audio = type;
        f.video = codecs;
    }
    d.note = "Cast session only";
    d.extraRows = {PanelRow{"Stream", orDash(reportText(media, "stream_type"))},
                   {"Media type", orDash(type)},
                   {"Codecs", orDash(codecs)},
                   {"Player mute", flag(latest, "muted")}};
    return d;
}
} // namespace sim
