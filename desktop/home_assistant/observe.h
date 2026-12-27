#pragma once
#include "panel/dashboard.h"
#include "home_assistant.h"
#include <chrono>

namespace sim {
Dashboard observed(const Endpoint& ep, ha::Millis now,
                   std::chrono::system_clock::time_point utc = std::chrono::system_clock::now(),
                   const puck::Settings& settings = {});
} // namespace sim
