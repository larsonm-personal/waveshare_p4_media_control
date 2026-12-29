#pragma once
#include "puck.h"
#include "output_log.h"
#include <denon/avr.h>
#include <puck_transport.hpp>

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
    bool due(Millis now) const { return report.phase == PK_TRIAL_PHASE_QUEUED || now >= report.next_read; }
    // Call when due and the worker is idle. No step means read the zone only.
    std::optional<Step> dispatch(Millis now);
    void finish(const Reply& reply, Millis started, Millis now);
    void sent(Millis now) const;
    void record(const denon::Zone& zone, Millis started, Millis now);
    void skipped(Millis now);
    void failed(const std::string& reason, Millis now);
    const denon::Zone* current(Millis now) const {
        return latest && now < report.valid_until ? &*latest : nullptr;
    }
    // The separate live trial keeps its original arming controls on Windows.
    Display show(Face& face, Millis now, bool rehearsal) const;
    bool valid() const { return validStart; }
    const std::string& elapsed() const { return duration; }

private:
    std::unique_ptr<abi::Session> owner = std::make_unique<abi::Session>(PK_MODE_TRIAL);
    PkTrialReport report{};
    puck::OutputLog output;
    double start;
    denon::SetVolume target{-80.0};
    bool validStart;
    std::optional<denon::Zone> latest;
    std::string duration;
    std::string message = "Connecting";
    void receive(PkTrialReport next, Millis now, const std::string& failure = {});
    void result(Millis now, const std::string& detail);
};
} // namespace puck
