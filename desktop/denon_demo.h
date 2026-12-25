#pragma once
#include "dashboard.h"
#include <denon/avr.h>
#include <volume.h>

namespace sim {
// An isolated fake main zone. No host, credentials, transport or live reader.
class DenonDemo {
public:
    enum class Setting { input, mode, compression, dynamicVolume };
    DenonDemo();
    void cycle(Setting setting, puck::Millis now);
    bool update(puck::Millis now); // True when a timer tick changes the display.
    void turn(int steps, puck::Millis now);
    void mute(puck::Millis now);
    void remote(puck::Millis now);
    void toggleLink(puck::Millis now);
    void togglePower(puck::Millis now);
    void toggleLoss();
    const std::string& lastPath() const { return encoded; }
    Dashboard snapshot() const;

private:
    void clearPending(puck::Millis now);
    void apply(const denon::Command& command, puck::Millis now);
    static constexpr double ceilingDb = -30;
    volume::Dial dial{{-80, ceilingDb}};
    volume::Level receiver{-45, false};
    struct Settings {
        denon::Input input = denon::Input::mediaPlayer;
        denon::SoundMode mode = denon::SoundMode::automatic;
        denon::Compression compression = denon::Compression::off;
        denon::DynamicVolume dynamicVolume = denon::DynamicVolume::off;
    } actual, reported;
    bool awaiting = false;
    bool online = true, powered = true, dropNext = false, lost = false;
    unsigned requests = 0;
    puck::Millis sentAt = 0;
    std::string message = "Ready";
    std::string encoded;
    std::string note = "Turn the dial or tap mute";
};
} // namespace sim
