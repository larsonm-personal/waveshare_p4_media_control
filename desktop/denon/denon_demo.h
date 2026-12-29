#pragma once
#include "panel/dashboard.h"
#include "output_log.h"
#include <denon/avr.h>
#include <puck_session.hpp>

namespace sim {
// An isolated fake main zone. No host, credentials, transport or live reader.
class DenonDemo {
public:
    enum class Setting { input, mode, compression, dynamicVolume };
    explicit DenonDemo(puck::OutputLog log = {});
    void cycle(Setting setting, puck::Millis now);
    bool update(puck::Millis now); // True when a timer tick changes the display.
    void turn(int steps, puck::Millis now);
    void press(puck::Key key, puck::Millis now);
    void remote(puck::Millis now);
    void toggleLink(puck::Millis now);
    void togglePower(puck::Millis now);
    void toggleLoss();
    const std::string& lastPath() const { return encoded; }
    Dashboard snapshot() const;

private:
    void waitForReply(puck::Millis now);
    void clearPending(puck::Millis now);
    void apply(const denon::Command& command, puck::Millis now);
    static constexpr double ceilingDb = -30;
    puck::OutputLog output;
    puck::Power panel;
    std::unique_ptr<puck::abi::Session> owner = std::make_unique<puck::abi::Session>(PK_MODE_DEMO);
    puck::abi::Adjustment dial;
    puck::abi::DemoSample receiver{-45, false};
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
