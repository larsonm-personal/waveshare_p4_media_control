#pragma once
#include <denon/avr.h>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace sim {
// The PC room and native recorder keep input formats distinct from the
// listening mode. Missing processing options remain unavailable.
inline nlohmann::json signalFields(const denon::Signal& s) {
    nlohmann::json fields{{"codec", s.codec},      {"rate", s.sampleRate},   {"hdmi_in", s.hdmiIn},
                          {"hdmi_out", s.hdmiOut}, {"loudness", s.loudness}, {"dynamic_eq", s.dynamicEq}};
    if (!s.channels.empty())
        fields["channels"] = s.channels;
    if (!s.hdrIn.empty())
        fields["hdr_in"] = s.hdrIn;
    if (!s.hdrOut.empty())
        fields["hdr_out"] = s.hdrOut;
    if (s.compression)
        fields["compression"] = denon::name(*s.compression);
    if (s.dynamicVolume)
        fields["dynamic_volume"] = denon::name(*s.dynamicVolume);
    return fields;
}

template <class T>
std::optional<T> signalSetting(const nlohmann::json& fields, const char* field, const char* option) {
    if (!fields.contains(field) || fields.at(field).is_null())
        return {};
    const auto command = denon::parseSetting(option, fields.at(field).get<std::string>());
    if (!command)
        throw std::runtime_error("Unknown receiver setting.");
    return std::get<T>(*command);
}

// Live UART input and saved recordings use the same public fields.
inline denon::Signal readSignalFields(const nlohmann::json& fields) {
    denon::Signal signal;
    signal.codec = fields.value("codec", "");
    signal.sampleRate = fields.value("rate", "");
    signal.hdmiIn = fields.value("hdmi_in", "");
    signal.hdmiOut = fields.value("hdmi_out", "");
    signal.channels = fields.value("channels", std::vector<std::string>{});
    signal.hdrIn = fields.value("hdr_in", "");
    signal.hdrOut = fields.value("hdr_out", "");
    signal.compression = signalSetting<denon::Compression>(fields, "compression", "compression");
    signal.dynamicVolume = signalSetting<denon::DynamicVolume>(fields, "dynamic_volume", "dynamic-volume");
    if (fields.contains("loudness") && !fields.at("loudness").is_null())
        signal.loudness = fields.at("loudness").get<bool>();
    if (fields.contains("dynamic_eq") && !fields.at("dynamic_eq").is_null())
        signal.dynamicEq = fields.at("dynamic_eq").get<bool>();
    return signal;
}

// Only public observations cross UART. Missing diagnostics must stay missing.
inline std::optional<denon::Reading> readDenon(const nlohmann::json& devices) {
    if (!devices.contains("denon"))
        return {};
    const auto& avr = devices.at("denon");
    if (!avr.contains("on"))
        return {};
    denon::Reading reading;
    if (!avr.at("on").get<bool>())
        return reading;
    auto& zone = reading.zone;
    zone.power = denon::Power::on;
    zone.input = avr.value("input", "");
    zone.listeningMode = avr.value("sound", "");
    if (avr.contains("db"))
        zone.volumeDb = avr.at("db").get<double>();
    if (avr.contains("muted"))
        zone.muted = avr.at("muted").get<bool>();
    if (denon::canReadSignal(zone) && avr.contains("signal"))
        reading.signal = readSignalFields(avr.at("signal"));
    return reading;
}
} // namespace sim
