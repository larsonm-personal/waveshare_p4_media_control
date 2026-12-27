#include "room_view.h"
#include <stdexcept>
#include <utility>

namespace sim {
Dashboard roomDashboard(const DenonMonitor& receiver, const PlayerView& player, const std::string& input,
                        puck::Millis now, const puck::Settings& settings) {
    auto d = receiver.snapshot(now, settings);
    auto& face = d.face;
    face.observer = "ROOM DIRECT";
    const auto* zone = receiver.currentZone(now);
    if (!zone || !denon::canReadSignal(*zone))
        return d;
    d.note = player.name() + " input  /  " + input;
    const auto& playback = player.report();
    const auto match = playback.match(receiver, input, now);
    if (match == puck::PlayerMatch::otherInput) {
        d.status = "Receiver only";
        return d;
    }

    const auto report = player.snapshot(now, settings);
    if (!report.connected) {
        d.status = report.status;
        d.note = "Denon still connected";
        face.warning = report.face.warning;
    } else if (match == puck::PlayerMatch::waiting) {
        d.status = "Waiting for " + player.name();
    } else if (match == puck::PlayerMatch::inactive) {
        d.status = "Cast HDMI inactive";
        face.warning = true;
    } else if (match != puck::PlayerMatch::attached) {
        d.status =
            player.isDisc() || player.isHeos() ? player.name() + "  /  " + report.status : report.status;
    } else {
        // Leave signal, HDMI, volume and mute with the main zone.
        const auto& media = report.face;
        playback.showOnReceiver(face, now);
        auto shown = [](const std::string& value) { return value.empty() ? "--" : value; };
        if (player.isHeos()) {
            d.status = "HEOS  /  " + report.status;
            d.note = media.detail.empty() ? report.note : media.detail;
            d.extraRows = report.extraRows;
        } else if (player.isDisc()) {
            d.status = "Disc  /  " + report.status;
            if (!media.notice.empty())
                d.note = "Elapsed time only";
            d.extraRows = report.rows;
            d.extraRows[0] = {"Sound mode", shown(zone->listeningMode)};
        } else {
            d.status = "Cast  /  " + face.audio;
            if (!media.detail.empty())
                d.note = media.detail;
            d.extraRows = {PanelRow{"Sound mode", shown(zone->listeningMode)},
                           {"Cast type", report.extraRows[1].value},
                           {"Cast codecs", report.extraRows[2].value},
                           {"Cast app", shown(player.appId())}};
        }
    }
    return d;
}

RoomWatch::RoomWatch(std::string castInput, std::string discInput)
    : cast(std::move(castInput)), disc(std::move(discInput)) {
    if (cast.empty() || disc.empty() || cast == disc)
        throw std::invalid_argument("Choose different Denon inputs for Cast and disc.");
}

std::string RoomWatch::update(const DenonMonitor& receiver, puck::Millis now) {
    const auto* zone = receiver.currentZone(now);
    std::string input;
    if (zone && denon::canReadSignal(*zone) && (zone->input == cast || zone->input == disc))
        input = zone->input;
    if (active == input && (input.empty() || since == receiver.inputSince()))
        return {};

    active = input;
    since = receiver.inputSince();
    ++session;
    player = PlayerView(active == disc ? PlayerKind::disc : PlayerKind::cast, session);
    const std::string request = active.empty() ? "none" : active == disc ? "disc" : "cast";
    return request + " " + std::to_string(session) + "\n";
}

Dashboard RoomWatch::snapshot(const DenonMonitor& receiver, puck::Millis now,
                              const puck::Settings& settings) const {
    if (!active.empty())
        return roomDashboard(receiver, player, active, now, settings);
    auto d = receiver.snapshot(now, settings);
    d.face.observer = "ROOM DIRECT";
    const auto* zone = receiver.currentZone(now);
    if (zone && denon::canReadSignal(*zone))
        d.status = "Receiver only";
    return d;
}

Dashboard RoomViewDemo::snapshot(puck::Millis now, const puck::Settings& settings) {
    const int phase = static_cast<int>((now / 4000) % 6);
    const bool disc = phase == 2;
    if (now >= next) {
        const denon::Zone zone{denon::Power::on, disc ? "BD" : "MPLAY", -42.5, false,
                               disc ? "Direct" : "Stereo"};
        const denon::Signal signal{disc ? "DTS-HD MA" : "PCM", "48 kHz", "2160p", "2160p"};
        receiver.record({zone, {}}, now, now);
        if (receiver.detailRequest())
            receiver.record({zone, signal}, now, now);
        watch.update(receiver, now);

        const bool paused = phase == 1;
        nlohmann::json track = {{"state", paused ? "PAUSED" : "PLAYING"},
                                {"title", "Mountain crossing"},
                                {"content_type", "video/mp4"},
                                {"codecs", "avc1, mp4a"},
                                {"rate", 1},
                                {"position_ms", paused ? 72000 : 68000 + now % 24000},
                                {"duration_ms", 160000}};
        if (phase == 4)
            track = {{"state", "PLAYING"},
                     {"title", "Harbor camera"},
                     {"stream_type", "LIVE"},
                     {"content_type", "video/webm"}};
        nlohmann::json sample = {{"cast_app_id", "Example"}, {"active_input", true}, {"playback", track}};
        if (phase == 5)
            sample = {{"unavailable", true}};
        if (disc) {
            const auto elapsed = 2640000 + now % 24000 - 8000;
            nlohmann::json movie = {{"state", "PLAYING"}, {"position_ms", elapsed}, {"duration_ms", 6600000}};
            sample = {{"playback", movie}};
        }
        sample["session"] = watch.sessionId();
        watch.reader().feed(sample.dump() + "\n", now);
        next = now + 1000;
    }
    auto d = watch.snapshot(receiver, now, settings);
    d.face.observer = "ROOM DEMO";
    return d;
}
} // namespace sim
