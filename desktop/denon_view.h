#pragma once
#include "dashboard.h"
#include <denon/avr.h>

namespace sim {
Dashboard denonUnavailable(const std::string& reason);
Dashboard denonDashboard(const denon::Reading& reading);

// The desktop owns polling. A fast zone read can schedule one optional
// follow-up on the same receiver, without holding back the first frame.
class DenonMonitor {
public:
    bool due(puck::Millis now) const { return details_ || now >= next_; }
    std::optional<denon::Zone> detailRequest() const;
    void record(denon::Reading result, puck::Millis started, puck::Millis now);
    void failed(const std::string& reason, puck::Millis now);
    Dashboard snapshot(puck::Millis now) const;

private:
    std::optional<denon::Reading> latest_;
    std::string reason_ = "Connecting";
    bool details_ = false;
    puck::Millis next_ = 0, zoneAt_ = 0, signalAt_ = 0;
};
} // namespace sim
