#pragma once
#include <demo_dial.h>

namespace ota_trial::lan {
bool linkedEvent(sim::DemoDial& dial, std::string_view line, puck::Millis now);
} // namespace ota_trial::lan
