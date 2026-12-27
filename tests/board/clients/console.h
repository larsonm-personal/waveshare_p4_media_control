#pragma once
#include "updates/session.h"
#include "updates/update_view.h"
#include <demo_dial.h>
#include <string_view>

namespace ota_trial {
maintenance::Screen inspectHandsets();
maintenance::Screen editHandsets();
void checkLayouts(const puck::PageBindings& pages);
const char* readLine();
void keyboardInput(std::string_view packet, puck::Millis now);
void poll(sim::DemoDial& room, maintenance::Screen shown, puck::Millis now);
void lanAction(sim::DemoDial& room, update_view::Action action);
bool browserCommand(maintenance::Screen shown, const char* line);
} // namespace ota_trial
