#pragma once
#include <demo_dial.h>
#include <optional>

namespace ota_trial {
// Simulated equipment belongs to the bench, outside the P4's flash.
std::optional<sim::MockEquipment::Snapshot> recallRoom(const sim::SceneSet& room);
void rememberRoom(const sim::DemoDial& dial);
} // namespace ota_trial
