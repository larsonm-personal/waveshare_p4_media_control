#pragma once
#include "panel/buttons.h"
#include "feed.h"
#include "output_log.h"
#include <string_view>

namespace sim {
class DenonMonitor;

// A dedicated manual remote. The desktop launcher owns the one paired device.
class ShieldRemote {
public:
    explicit ShieldRemote(bool simulated, std::string input = {}, puck::OutputLog log = {});
    bool offlineDemo() const { return demo.has_value(); }
    void feed(std::string_view bytes, puck::Millis now);
    void finish() { closed = true; }
    // Polling can prepare several snapshots before the host presents one.
    void presented(const Dashboard& frame) { shownRevision = frame.shieldRevision; }
    std::string press(puck::Key key, Tool tool, puck::Millis now);
    // When linked, hold one tap until a new main-zone read confirms its destination.
    bool checkingInput() const { return heldKey.has_value(); }
    std::string updateInput(const DenonMonitor& receiver, puck::Millis now);
    Dashboard snapshot(puck::Millis now) const;

private:
    puck::OutputLog output;
    std::optional<DemoTv> demo;
    std::string requiredInput, currentInput;
    bool standby = false;
    std::optional<std::string> heldKey;
    std::optional<unsigned> shownRevision;
    ReportReader reports;
    std::string feedback;
    nlohmann::json report;
    puck::Millis received = 0, pressed = 0;
    puck::Key last = puck::Key::none;
    bool closed = false, awaitingClient = false;
};
} // namespace sim
