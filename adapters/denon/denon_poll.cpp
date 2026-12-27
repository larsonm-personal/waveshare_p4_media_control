#include "denon_poll.h"
#include <utility>

namespace puck {
std::optional<denon::Zone> DenonPoll::detailRequest() const {
    if (next_ == Request::details)
        return latest_->zone;
    return {};
}

void DenonPoll::record(denon::Reading result, Millis started, Millis now, bool pollDetails) {
    if (now - started >= denonExpiry) {
        failed("Reading expired", now);
        return;
    }
    const auto* previous = currentZone(now);
    if (!previous || previous->power != result.zone.power || previous->input != result.zone.input)
        inputAt_ = now;

    const auto request = next_;
    next_ = Request::zone;
    if (request != Request::details)
        zoneDue_ = now + 2000;
    if (request == Request::details || !pollDetails) {
        // Use the complete result even when the optional signal was missing.
        signalAt_ = started;
    } else {
        const bool same =
            request == Request::zone && previous && denon::sameSignalSource(*previous, result.zone);
        if (same && now - signalAt_ < denonExpiry)
            result.signal = latest_->signal;
        if (denon::canReadSignal(result.zone) && (!same || now - signalAt_ >= 4000))
            next_ = Request::details;
    }
    zoneAt_ = started;
    latest_ = std::move(result);
}

void DenonPoll::failed(const std::string& reason, Millis now) {
    latest_.reset();
    reason_ = reason;
    next_ = Request::zone;
    zoneDue_ = now + 5000;
}

const denon::Zone* DenonPoll::currentZone(Millis now) const {
    return latest_ && now - zoneAt_ < denonExpiry ? &latest_->zone : nullptr;
}

DenonPoll::Status DenonPoll::status(Millis now) const {
    if (!latest_)
        return Status::unavailable;
    if (!currentZone(now))
        return Status::expired;
    if (latest_->signal && now - signalAt_ < denonExpiry)
        return Status::signal;
    return Status::zone;
}

std::optional<denon::Reading> DenonPoll::reading(Millis now) const {
    if (status(now) == Status::signal)
        return latest_;
    if (const auto* zone = currentZone(now))
        return denon::Reading{*zone, {}};
    return {};
}

std::string DenonPoll::unavailable(Millis now) const {
    return status(now) == Status::expired ? "Reading expired" : reason_;
}
} // namespace puck
