#pragma once
#include "puck.h"
#include "output_log.h"
#include <denon/avr.h>

namespace puck {
// One manual change per process. The UI thread owns state, and one worker
// executes a returned step and its first readback in order.
class DenonStep {
public:
    struct Step {
        denon::Zone before;
        denon::SetVolume target{-80.0};
        Millis remainingMs{};
    };
    struct Reply {
        std::optional<denon::Zone> zone;
        std::optional<denon::SendResult> write{}; // Empty on a read-only poll.
    };
    struct Display {
        std::string status, note;
        bool canArm = false;
    };

    explicit DenonStep(double startDb, puck::OutputLog log = {});
    void arm(Millis now);
    void cancel();
    void turn(int steps, Millis now);
    void tick(Millis now);
    bool due(Millis now) const { return phase == Phase::queued || now >= nextRead; }
    // Call when due and the worker is idle. No step means read the zone only.
    std::optional<Step> dispatch(Millis now);
    void finish(const Reply& reply, Millis started, Millis now);
    void sent(Millis now) const;
    void record(const denon::Zone& zone, Millis started, Millis now);
    void skipped(Millis now);
    void failed(const std::string& reason, Millis now);
    const denon::Zone* current(Millis now) const { return fresh(now) ? &*latest : nullptr; }
    // The separate live trial keeps its original arming controls on Windows.
    Display show(Face& face, Millis now, bool rehearsal) const;
    bool valid() const { return validStart; }
    const std::string& elapsed() const { return duration; }

private:
    enum class Phase { watching, armed, queued, verifying, confirmed, stopped };
    Phase phase = Phase::watching;
    puck::OutputLog output;
    double start;
    denon::SetVolume target{-80.0};
    bool validStart;
    std::optional<denon::Zone> latest;
    Millis sampled = 0, nextRead = 0, deadline = 0;
    Millis requestedAt = 0;
    std::string duration;
    int checks = 0;
    std::string message = "Connecting";
    bool fresh(Millis now) const;
    bool ready(Millis now) const;
    void stop(const std::string& reason);
    void result(Millis now, const std::string& detail);
};
} // namespace puck
