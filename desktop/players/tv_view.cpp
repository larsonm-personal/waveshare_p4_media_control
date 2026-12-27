#include "tv_view.h"
#include <utility>

namespace sim {
using Json = nlohmann::json;

void TvView::feed(std::string_view bytes, puck::Millis now) {
    reports.feed(bytes, now, [&](Json report, puck::Millis started) {
        latest = std::move(report);
        sampled = started;
    });
}

Dashboard TvView::snapshot(const DenonMonitor& receiver, puck::Millis now,
                           const puck::Settings& settings) const {
    auto d = receiver.snapshot(now, settings);
    d.face.observer = "TV + AVR DIRECT";
    d.rows[0].label = "AVR power";
    const auto* zone = receiver.currentZone(now);
    if (!zone || zone->power != denon::Power::standby)
        d.rows[1].label = "AVR input";
    d.hint = "Read only. Compare the TV source with the receiver input.";
    if (!d.connected) {
        // Keep the reason on the receiver dial. The lower panel belongs to the TV.
        d.face.audio = d.status;
        d.face.notice.clear();
    }

    // The launcher samples the subscribed client once a second, even on a quiet input.
    const bool waiting = !stopped && latest.is_null();
    const bool fresh =
        !stopped && latest.is_object() && !latest.contains("unavailable") && now - sampled < 4000;
    d.face.warning = !waiting && !fresh;
    if (!fresh) {
        if (stopped)
            d.status = "LG reader stopped";
        else if (waiting)
            d.status = "Waiting for LG";
        else if (now - sampled >= 4000)
            d.status = "LG reading expired";
        else
            d.status = "LG unavailable";
        d.connected = false;
        d.note = "TV power unknown";
        d.face.mediaFormat = "LG   --";
        d.extraRows = {PanelRow{"LG power", "--"}, {"LG input", "--"}, {"App ID", "--"}, {"Sound out", "--"}};
        return d;
    }

    auto field = [&](const char* key) { return reportText(latest, key); };
    auto shown = [](const std::string& s) { return s.empty() ? "--" : s; };
    const auto input = field("input_id"), title = field("app_title"), app = field("app_id");
    const auto power = field("power"), model = field("model");
    auto source = title.empty() ? app : title;
    if (!input.empty())
        source = input;
    d.face.mediaFormat = "LG   " + shown(source.empty() ? power : source);
    d.status = model.empty() ? "LG TV" : "LG   " + model;
    d.note = input.empty() ? title : field("input_label");
    d.extraRows = {PanelRow{"LG power", shown(power)},
                   {"LG input", shown(input)},
                   {"App ID", shown(app)},
                   {"Sound out", shown(field("sound_output"))}};
    return d;
}

Dashboard TvViewDemo::snapshot(puck::Millis now, const puck::Settings& settings) {
    if (now >= next) {
        const auto phase = (now / 4000) % 6;
        if (phase == 5) {
            receiver.failed("AVR unavailable", now);
        } else {
            const bool disc = phase == 1, app = phase == 2;
            const denon::Zone zone{denon::Power::on,
                                   disc  ? "BD"
                                   : app ? "TV Audio"
                                         : "MPLAY",
                                   -42.5, false, disc ? "Direct" : "Stereo"};
            const denon::Signal signal{disc ? "DTS-HD MA" : "PCM", "48 kHz", app ? "" : "2160p",
                                       app ? "" : "2160p"};
            receiver.record({zone, {}}, now, now);
            if (receiver.detailRequest())
                receiver.record({zone, signal}, now, now);
        }
        Json report = {{"model", "Demo TV"}, {"power", "Active"}, {"sound_output", "external_arc"}};
        if (phase == 4)
            report = {{"unavailable", true}};
        else if (phase == 3)
            report = {{"model", "Demo TV"}, {"power", "Active Standby"}};
        else if (phase == 2)
            report.update({{"app_id", "app.movies"}, {"app_title", "Movies"}});
        else
            report.update({{"input_id", "HDMI3"}, {"input_label", "Receiver"}, {"app_id", "external.av"}});
        tv.feed(report.dump() + "\n", now);
        next = now + 1000;
    }
    auto d = tv.snapshot(receiver, now, settings);
    d.face.observer = "TV + AVR DEMO";
    return d;
}
} // namespace sim
