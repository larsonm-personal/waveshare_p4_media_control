#include "denon_face.h"
#include "signal_text.h"

namespace puck {
namespace {
Face baseFace(const Settings& settings) {
    Face face;
    face.settings = settings;
    face.observer = "DENON DIRECT";
    face.source = "Main zone";
    return face;
}
} // namespace

Face denonIdle(const std::string& reason, const Settings& settings) {
    Face face = baseFace(settings);
    face.audio = reason == "Connecting" ? "Connecting" : "No data";
    if (reason == "Reading expired") {
        face.notice = reason;
        face.warning = true;
    }
    return face;
}

Face denonFace(const denon::Reading& reading, const Settings& settings) {
    Face face = baseFace(settings);
    const auto& zone = reading.zone;
    if (zone.power == denon::Power::standby) {
        face.audio = "Standby";
        return face;
    }
    face.source = zone.input.empty() ? "Main zone" : zone.input;
    if (zone.volumeDb)
        face.showDb(*zone.volumeDb);
    face.muted = zone.muted.value_or(false);
    face.audio = settings.showAudio && !zone.listeningMode.empty() ? "Mode  " + zone.listeningMode : "";
    if (reading.signal) {
        const auto& signal = *reading.signal;
        if (settings.showAudio && !signal.codec.empty()) {
            // Leave room for the channel count and sample rate on one line.
            face.detail = audioSignal(signal);
            if (signal.channels.empty())
                face.detail = "Signal  " + face.detail;
        }
        const auto input = hdmiSignal(signal.hdmiIn, signal.hdrIn);
        const auto output = hdmiSignal(signal.hdmiOut, signal.hdrOut);
        auto value = [](const std::string& s) { return s.empty() ? "--" : s; };
        if (!signal.hdrIn.empty() || !signal.hdrOut.empty())
            face.video = value(input) + " > " + value(output);
        else if (!input.empty() || !output.empty())
            face.video = "In " + value(input) + "  /  Out " + value(output);
    }
    return face;
}
} // namespace puck
