#pragma once
#include "panel/dashboard.h"
#include <denon/denon_poll.h>

namespace sim {
Dashboard denonUnavailable(const std::string& reason, const puck::Settings& settings = {});
Dashboard denonDashboard(const denon::Reading& reading, const puck::Settings& settings = {});

class DenonMonitor : public puck::DenonPoll {
public:
    Dashboard snapshot(puck::Millis now, const puck::Settings& settings = {}) const;
};
} // namespace sim
