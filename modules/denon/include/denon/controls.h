#pragma once
#include <optional>
#include <string>
#include <string_view>
#include <variant>

namespace denon {
enum class Power { standby, on };
enum class Input {
    bluRay,
    mediaPlayer,
    cableSat,
    bluetooth,
    tvAudio,
    network,
    game,
    aux1,
    aux2,
    cd,
    phono,
    tuner
};
enum class Compression { off, low, medium, high, automatic };
enum class DynamicVolume { off, light, medium, heavy };
enum class SoundMode { automatic, stereo, direct, pureDirect };
struct SetVolume {
    double db;
};
struct SetMute {
    bool muted;
};
struct SetLoudness {
    bool enabled;
};
struct SetDynamicEq {
    bool enabled;
};

// One absolute main-zone command, shared by the simulator and transport.
using Command = std::variant<Power, Input, SoundMode, Compression, DynamicVolume, SetVolume, SetMute,
                             SetLoudness, SetDynamicEq>;

const char* name(Input input);
const char* name(SoundMode mode);
const char* name(Compression mode);
const char* name(DynamicVolume mode);
std::optional<Input> inputFromName(std::string_view source);
// Accept only named receiver options. Used by both scene files and the console.
std::optional<Command> parseSetting(std::string_view key, std::string_view value);
std::optional<std::string> commandPath(const Command& command);
} // namespace denon
