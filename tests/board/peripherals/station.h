#pragma once
#include <access.h>
#include <demo_dial.h>

namespace ota_trial::station {
// Replace only the radio's station report. HTTPS, session checks and the
// room's reaction to a missing link still run on the P4.
local_admin::Station current();
void reconnect(sim::DemoDial& dial, puck::Millis now);
bool interrupt(sim::DemoDial& dial, std::string_view event, puck::Millis now);
bool roomEvent(sim::DemoDial& dial, std::string_view event, puck::Millis now);
} // namespace ota_trial::station
