#include "denon_view.h"
#include <utility>

namespace sim {
namespace {
constexpr puck::Millis expiry = 6000;
std::string orDash(const std::string& text) { return text.empty() ? "--" : text; }
} // namespace

Dashboard denonUnavailable(const std::string& reason) {
    Dashboard d;
    d.face.observer = "DENON DIRECT";
    d.face.source = "Main zone";
    d.face.audio = reason == "Connecting" ? "Connecting" : "No data";
    if (reason == "Reading expired") {
        d.face.notice = reason;
        d.face.warning = true;
    }
    d.rows = {PanelRow{"Power","Unknown"}, {"Input","--"}, {"Volume","--"}, {"Mute","--"}};
    d.status = reason;
    d.note = "Direct LAN  /  Read only";
    return d;
}

Dashboard denonDashboard(const denon::Reading& reading) {
    auto d = denonUnavailable("Connected");
    d.connected = true;
    auto& face = d.face;
    const auto& zone = reading.zone;
    const std::string db = zone.volumeDb ? puck::dbText(*zone.volumeDb) : "--";
    const std::string volume = zone.volumeDb ? db + " dB" : db;
    const std::string mute = !zone.muted ? "--" : (*zone.muted ? "On" : "Off");
    if (zone.power == denon::Power::standby) {
        face.audio = "Standby";
        d.rows = {PanelRow{"Power","Standby"}, {"Last input",orDash(zone.input)},
                  {"Last level",volume}, {"Last mute",mute}};
        d.note = "Last reported settings";
        return d;
    }
    face.source = zone.input.empty() ? "Main zone" : zone.input;
    if (zone.volumeDb) face.showDb(*zone.volumeDb);
    face.muted = zone.muted.value_or(false);
    face.audio = zone.listeningMode.empty() ? "" : "Mode  " + zone.listeningMode;
    d.rows = {PanelRow{"Power","On"}, {"Input",orDash(zone.input)}, {"Volume",volume}, {"Mute",mute}};
    d.note = "Main zone  /  Direct LAN";
    if (reading.signal) {
        const auto& signal = *reading.signal;
        auto toggle = [](std::optional<bool> value) {
            return !value ? "--" : *value ? "On" : "Off";
        };
        d.audioRows = {PanelRow{"Compression", signal.compression ? denon::name(*signal.compression) : "--"},
                       {"Dynamic Vol", signal.dynamicVolume ? denon::name(*signal.dynamicVolume) : "--"},
                       {"Loudness", toggle(signal.loudness)}, {"Dynamic EQ", toggle(signal.dynamicEq)}};
        if (!signal.codec.empty()) {
            face.detail = "Signal  " + signal.codec;
            if (!signal.sampleRate.empty()) face.detail += "  " + signal.sampleRate;
        }
        if (!signal.hdmiIn.empty() || !signal.hdmiOut.empty())
            d.note = "HDMI  In " + orDash(signal.hdmiIn) + "  /  Out " + orDash(signal.hdmiOut);
    }
    return d;
}

std::optional<denon::Zone> DenonMonitor::detailRequest() const {
    if (details_) return latest_->zone;
    return {};
}

void DenonMonitor::record(denon::Reading result, puck::Millis started, puck::Millis now) {
    if (now - started >= expiry) {
        failed("Reading expired", now);
        return;
    }
    if (details_) {
        // The follow-up includes a second main-zone observation.
        signalAt_ = started;
        details_ = false;
    } else {
        const bool same = latest_ && now - zoneAt_ < expiry &&
                          denon::sameSignalSource(latest_->zone, result.zone);
        if (same && now - signalAt_ < expiry) result.signal = latest_->signal;
        details_ = denon::canReadSignal(result.zone) && (!same || now - signalAt_ >= 4000);
        next_ = now + 2000;
    }
    zoneAt_ = started;
    latest_ = std::move(result);
}

void DenonMonitor::failed(const std::string& reason, puck::Millis now) {
    latest_.reset();
    details_ = false;
    reason_ = reason;
    next_ = now + 5000;
}

Dashboard DenonMonitor::snapshot(puck::Millis now) const {
    if (!latest_) return denonUnavailable(reason_);
    if (now - zoneAt_ >= expiry) return denonUnavailable("Reading expired");
    if (now - signalAt_ >= expiry) return denonDashboard({latest_->zone, {}});
    return denonDashboard(*latest_);
}
} // namespace sim
