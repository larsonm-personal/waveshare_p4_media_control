#pragma once
#include <ha_observer.h>
#include <sequence.h>

namespace ha {
struct SwitchAction {
    std::string entity;
    bool on{};
};

// One scene worker, with validated entity IDs in plan order. Only the worker
// can request another attempt. The transport completes each request once.
class Switches {
public:
    Switches(const std::vector<std::string>& entities, const av::Policy& policy);
    void startScene();
    void sample(av::State& seen) const;
    std::optional<std::string> nextRead(const av::Decision& step, Millis now);
    // Call between scenes only. Lost observations wait for the next goal or reconnect.
    std::optional<std::string> refresh(Millis now);
    // True only when a new, usable on/off observation was accepted.
    bool recordRead(const Reply& reply, Millis now);

    // Dispatch immediately. Even a successful POST needs a subsequent GET.
    std::optional<SwitchAction> beginWrite(const av::Decision& step, Millis now);
    void recordWrite(Outcome result);
    Outcome lastWrite() const { return acknowledgement; }
    const av::Command& inFlight() const { return writing; }
    // The same account authorizes both switches and lighting scenes.
    void stop();
    bool stopped() const { return sessionStopped; }

private:
    struct Slot {
        std::string id;
        av::Reading<av::Power> reading{};
        unsigned attempted = 0;
        bool guarded = false;
        bool disabled = false;
    };
    struct Pending {
        std::size_t slot{};
        Millis started{};
        bool discard = false;
    };
    std::vector<Slot> slots;
    std::optional<Pending> pending;
    av::Command writing;
    Millis sentAt = 0;
    Outcome acknowledgement = Outcome::pending;
    Millis timeout;
    bool sessionStopped = false;

    bool handlePermanentError(std::size_t index, Outcome outcome);
};
} // namespace ha
