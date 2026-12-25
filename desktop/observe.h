#pragma once
#include "dashboard.h"
#include "home_assistant.h"

namespace sim {
Dashboard observed(const Endpoint& ep, ha::Millis now);
} // namespace sim
