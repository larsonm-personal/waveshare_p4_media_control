#include "denon_view.h"
#include <denon/denon_face.h>

namespace sim {
namespace {
std::string orDash(const std::string& text) {
    return text.empty() ? "--" : text;
}
} // namespace

Dashboard denonUnavailable(const std::string& reason, const puck::Settings& settings) {
    Dashboard d;
    d.face = puck::denonIdle(reason, settings);
    d.rows = {PanelRow{"Power", "Unknown"}, {"Input", "--"}, {"Volume", "--"}, {"Mute", "--"}};
    d.status = reason;
    d.note = "Direct LAN  /  Read only";
    return d;
}

Dashboard denonDashboard(const denon::Reading& reading, const puck::Settings& settings) {
    Dashboard d;
    d.face = puck::denonFace(reading, settings);
    d.connected = true;
    d.status = "Connected";
    const auto& zone = reading.zone;
    const std::string db = zone.volumeDb ? puck::dbText(*zone.volumeDb) : "--";
    const std::string volume = zone.volumeDb ? db + " dB" : db;
    const std::string mute = !zone.muted ? "--" : (*zone.muted ? "On" : "Off");
    if (zone.power == denon::Power::standby) {
        d.rows = {PanelRow{"Power", "Standby"},
                  {"Last input", orDash(zone.input)},
                  {"Last level", volume},
                  {"Last mute", mute}};
        d.note = "Last reported settings";
        return d;
    }
    d.rows = {PanelRow{"Power", "On"}, {"Input", orDash(zone.input)}, {"Volume", volume}, {"Mute", mute}};
    d.note = "Main zone  /  Direct LAN";
    if (reading.signal) {
        const auto& signal = *reading.signal;
        auto toggle = [](std::optional<bool> value) { return !value ? "--" : *value ? "On" : "Off"; };
        d.extraRows = {PanelRow{"Compression", signal.compression ? denon::name(*signal.compression) : "--"},
                       {"Dynamic Vol", signal.dynamicVolume ? denon::name(*signal.dynamicVolume) : "--"},
                       {"Loudness", toggle(signal.loudness)},
                       {"Dynamic EQ", toggle(signal.dynamicEq)}};
        if (!d.face.video.empty())
            d.note = "HDMI  " + d.face.video;
    }
    return d;
}

Dashboard DenonMonitor::snapshot(puck::Millis now, const puck::Settings& settings) const {
    const auto sample = reading(now);
    return sample ? denonDashboard(*sample, settings) : denonUnavailable(unavailable(now), settings);
}
} // namespace sim
