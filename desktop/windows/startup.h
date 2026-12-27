#pragma once
#include "launch.h"
#include "config/config_store.h"

namespace sim {
// Windows startup owns the process arguments and local settings location.
// The launcher parser stays usable without a window or filesystem access.
Launch launchOptions();
std::filesystem::path configPath();
Json readConfig(const Launch& launch);
} // namespace sim
