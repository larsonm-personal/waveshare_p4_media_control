#pragma once
#include "puck.h"
#include <denon/avr.h>

namespace puck {
inline constexpr Millis denonExpiry = 6000;

// The UI owns this state. Run one request at a time on the receiver worker.
// Publish each zone before asking for diagnostics and a confirming zone read.
class DenonPoll {
public:
    // Call between reads to start a new cycle without cached diagnostics.
    void refresh() { next_ = Request::refresh; }
    bool due(Millis now) const { return next_ != Request::zone || now >= zoneDue_; }
    std::optional<denon::Zone> detailRequest() const;
    // Disable follow-ups for zone-only users and one-shot combined reads.
    void record(denon::Reading result, Millis started, Millis now, bool pollDetails = true);
    void failed(const std::string& reason, Millis now);
    const denon::Zone* currentZone(Millis now) const;
    // When the most recent successful zone read was started.
    Millis zoneStarted() const { return zoneAt_; }
    // Time this uninterrupted, powered input was first observed.
    Millis inputSince() const { return inputAt_; }
    // A display can redraw just when a signal or zone ages out.
    enum class Status { unavailable, expired, zone, signal };
    Status status(Millis now) const;
    std::optional<denon::Reading> reading(Millis now) const;
    std::string unavailable(Millis now) const;

private:
    std::optional<denon::Reading> latest_;
    std::string reason_ = "Connecting";
    enum class Request { zone, refresh, details };
    Request next_ = Request::zone;
    Millis zoneDue_ = 0, zoneAt_ = 0, signalAt_ = 0, inputAt_ = 0;
};
} // namespace puck
