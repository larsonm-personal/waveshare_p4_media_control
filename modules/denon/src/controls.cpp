#include <denon/avr.h>
#include <cmath>
#include <iterator>

namespace denon {
namespace {
struct Option {
    const char* label;
    const char* code;
};
// In enum order. The receiver can report a factory label or an SI code.
constexpr Option inputs[] = {{"Blu-ray", "BD"},   {"Media Player", "MPLAY"}, {"CBL/SAT", "SAT/CBL"},
                             {"Bluetooth", "BT"}, {"TV Audio", "TV"},        {"Network", "NET"},
                             {"Game", "GAME"},    {"AUX1", "AUX1"},          {"AUX2", "AUX2"},
                             {"CD", "CD"},        {"Phono", "PHONO"},        {"Tuner", "TUNER"}};
constexpr Option soundModes[] = {
    {"Auto", "AUTO"}, {"Stereo", "STEREO"}, {"Direct", "DIRECT"}, {"Pure Direct", "PURE%20DIRECT"}};
constexpr Option compression[] = {
    {"Off", "OFF"}, {"Low", "LOW"}, {"Medium", "MID"}, {"High", "HI"}, {"Auto", "AUTO"}};
constexpr Option leveling[] = {{"Off", "OFF"}, {"Light", "LIT"}, {"Medium", "MED"}, {"Heavy", "HEV"}};

// Setup has discrete commands. Never infer a toggle from the last key pressed.
constexpr Option menuKeys[] = {{"up", "CUP"},
                               {"down", "CDN"},
                               {"left", "CLT"},
                               {"right", "CRT"},
                               {"select", "ENT"},
                               {"back", "RTN"},
                               {"option", "OPT"},
                               {"info", "INF"},
                               {"setup_open", "MEN%20ON"},
                               {"setup_close", "MEN%20OFF"}};

template <class Enum, size_t N> Option option(const Option (&list)[N], Enum value) {
    const auto index = static_cast<size_t>(value);
    return index < N ? list[index] : Option{"", ""};
}

bool equalName(std::string_view a, std::string_view b) {
    if (a.size() != b.size())
        return false;
    auto upper = [](char c) { return c >= 'a' && c <= 'z' ? c - 'a' + 'A' : int(c); };
    for (size_t i = 0; i < a.size(); ++i)
        if (upper(a[i]) != upper(b[i]))
            return false;
    return true;
}

template <class Enum, size_t N>
std::optional<Command> selection(const Option (&options)[N], std::string_view value) {
    for (size_t i = 0; i < N; ++i)
        if (equalName(value, options[i].label))
            return static_cast<Enum>(i);
    return {};
}

std::optional<std::string> direct(const char* prefix, const char* code) {
    if (!*code)
        return {};
    return std::string("/goform/formiPhoneAppDirect.xml?") + prefix + code;
}

std::optional<std::string> volumePath(double db) {
    if (!std::isfinite(db) || db < -80 || db > 18 || std::fmod(db, 0.5) != 0)
        return {};
    const int halves = static_cast<int>(std::abs(db) * 2);
    std::string path = "/goform/formiPhoneAppVolume.xml?1+";
    if (db < 0)
        path += '-';
    path += std::to_string(halves / 2);
    path += halves % 2 ? ".5" : ".0";
    return path;
}
} // namespace

const char* name(Input input) {
    return option(inputs, input).label;
}
const char* name(SoundMode mode) {
    return option(soundModes, mode).label;
}
const char* name(Compression mode) {
    return option(compression, mode).label;
}
const char* name(DynamicVolume mode) {
    return option(leveling, mode).label;
}

std::optional<Input> inputFromName(std::string_view source) {
    if (equalName(source, "GAME1"))
        return Input::game;
    if (equalName(source, "SAT&CBL"))
        return Input::cableSat;
    for (size_t i = 0; i < std::size(inputs); ++i) {
        if (equalName(source, inputs[i].label) || equalName(source, inputs[i].code))
            return static_cast<Input>(i);
    }
    return {};
}

std::optional<Command> parseMenuKey(std::string_view key) {
    return selection<MenuKey>(menuKeys, key);
}

std::optional<Command> parseSetting(std::string_view key, std::string_view value) {
    if (key == "input") {
        if (auto input = inputFromName(value))
            return *input;
    }
    if (key == "mode")
        return selection<SoundMode>(soundModes, value);
    if (key == "compression")
        return selection<Compression>(compression, value);
    if (key == "dynamic-volume")
        return selection<DynamicVolume>(leveling, value);
    const bool on = equalName(value, "on");
    if (!on && !equalName(value, "off"))
        return {};
    if (key == "loudness")
        return SetLoudness{on};
    if (key == "dynamic-eq")
        return SetDynamicEq{on};
    return {};
}

std::optional<std::string> commandPath(const Command& command) {
    if (auto p = std::get_if<Power>(&command))
        return *p == Power::on ? "/goform/formiPhoneAppPower.xml?1+PowerOn"
                               : "/goform/formiPhoneAppPower.xml?1+PowerStandby";
    if (auto v = std::get_if<SetVolume>(&command))
        return volumePath(v->db);
    if (auto m = std::get_if<SetMute>(&command))
        return m->muted ? "/goform/formiPhoneAppMute.xml?1+MuteOn"
                        : "/goform/formiPhoneAppMute.xml?1+MuteOff";
    if (auto key = std::get_if<MenuKey>(&command))
        return direct("MN", option(menuKeys, *key).code);
    if (auto i = std::get_if<Input>(&command))
        return direct("SI", option(inputs, *i).code);
    if (auto m = std::get_if<SoundMode>(&command))
        return direct("MS", option(soundModes, *m).code);
    if (auto c = std::get_if<Compression>(&command))
        return direct("PSDRC%20", option(compression, *c).code);
    if (auto v = std::get_if<DynamicVolume>(&command))
        return direct("PSDYNVOL%20", option(leveling, *v).code);
    if (auto l = std::get_if<SetLoudness>(&command))
        return direct("PSLOM%20", l->enabled ? "ON" : "OFF");
    if (auto e = std::get_if<SetDynamicEq>(&command))
        return direct("PSDYNEQ%20", e->enabled ? "ON" : "OFF");
    return {};
}

bool canReadSignal(const Zone& zone) {
    return zone.power == Power::on && !zone.input.empty();
}

bool sameSignalSource(const Zone& before, const Zone& after) {
    return canReadSignal(before) && canReadSignal(after) && before.input == after.input &&
           before.listeningMode == after.listeningMode;
}

bool sameControlState(const Zone& expected, const Zone& current) {
    return sameSignalSource(expected, current) && current.volumeDb && current.muted &&
           current.volumeDb == expected.volumeDb && current.muted == expected.muted;
}

bool needsSignal(const Command& command) {
    return std::holds_alternative<Compression>(command) || std::holds_alternative<DynamicVolume>(command) ||
           std::holds_alternative<SetLoudness>(command) || std::holds_alternative<SetDynamicEq>(command);
}

// Receiver labels vary in case, spacing and punctuation (DTS-HD, DOLBY D+, etc.).
static std::string normalized(std::string_view text) {
    std::string key;
    for (char c : text) {
        if (c >= 'a' && c <= 'z')
            key += static_cast<char>(c - 'a' + 'A');
        else if ((c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '+')
            key += c;
    }
    return key;
}

const char* compressionBlock(const Reading& reading, std::optional<Compression> level) {
    const auto& zone = reading.zone;
    if (zone.power != Power::on)
        return "Standby";
    if (!canReadSignal(zone) || !reading.signal)
        return "No data";
    const auto& signal = *reading.signal;
    const auto codec = normalized(signal.codec);
    const auto mode = normalized(zone.listeningMode);
    if (codec.empty() || mode.empty())
        return "No data";
    if (codec.find("PCM") != std::string::npos)
        return "PCM";
    // Start with the decoder modes we can rehearse. The control flag in
    // diagnostics still has the final say for the current soundtrack.
    if (mode != "AUTO" && mode != "STEREO" && mode.find("DOLBY") == std::string::npos &&
        mode.find("DTS") == std::string::npos)
        return "Mode";
    if (codec.find("DTS") == 0) {
        if (signal.compression && level == Compression::automatic)
            return "No Auto";
    } else {
        const bool dolby = codec == "DOLBYD" || codec == "DOLBYD+" || codec == "DD" || codec == "DD+" ||
                           codec.find("DOLBYDIGITAL") == 0 || codec.find("DOLBYATMOS") == 0 ||
                           codec.find("DOLBYTRUEHD") == 0 || codec.find("TRUEHD") == 0;
        if (!dolby)
            return "Format";
        if (!signal.loudness)
            return "No LM";
        if (!*signal.loudness)
            return "LM off";
    }
    return signal.compression ? nullptr : "No DRC";
}

// Missing fields cannot confirm a request. Some settings depend on the signal.
std::optional<bool> matches(const Reading& reading, const Command& command) {
    if (auto p = std::get_if<Power>(&command))
        return reading.zone.power == *p;
    if (reading.zone.power != Power::on)
        return {};
    if (auto v = std::get_if<SetVolume>(&command); v && reading.zone.volumeDb)
        return *reading.zone.volumeDb == v->db;
    if (auto m = std::get_if<SetMute>(&command); m && reading.zone.muted)
        return *reading.zone.muted == m->muted;
    if (auto input = std::get_if<Input>(&command)) {
        if (reading.zone.input.empty())
            return {};
        return inputFromName(reading.zone.input) == *input;
    }
    if (auto mode = std::get_if<SoundMode>(&command)) {
        if (reading.zone.listeningMode.empty())
            return {};
        return equalName(reading.zone.listeningMode, name(*mode));
    }
    if (!reading.signal)
        return {};
    const auto& s = *reading.signal;
    if (auto c = std::get_if<Compression>(&command)) {
        // The AVR can retain a DRC value on a soundtrack where it cannot be changed.
        if (compressionBlock(reading, *c))
            return {};
        return *s.compression == *c;
    }
    if (auto v = std::get_if<DynamicVolume>(&command); v && s.dynamicVolume)
        return *s.dynamicVolume == *v;
    if (auto l = std::get_if<SetLoudness>(&command); l && s.loudness)
        return *s.loudness == l->enabled;
    if (auto e = std::get_if<SetDynamicEq>(&command); e && s.dynamicEq)
        return *s.dynamicEq == e->enabled;
    return {};
}
} // namespace denon
