#pragma once
#include "puck.h"
#include <scenes/scene_target.h>
#include <shortcuts.h>
#include <string>

namespace sim {
// The native trace and ESP-IDF use the same compiled public settings.
struct DialDefaults : sim::SceneSet {
    puck::Settings settings;
    puck::PageBindings pages;
    page_config::Shortcuts shortcuts;
    // Owned strings can come from flash or an imported wheel. Index zero is the All off action.
    std::array<std::string, 5> draftPrefixes{};
    equipment_button::Slots equipment;
    void setEquipmentButton(std::size_t slot, const equipment_button::Button& button) {
        equipment.at(slot) = button;
        pages.home.ring[slot] = puck::equipmentKeys[slot];
        pages.home.labels[slot] = button.caption();
    }
    // Keep only the public label and catalog identity.
    struct IrButton {
        std::string label, catalog;
    };
    std::array<IrButton, 4> ir{};
    void setIrButton(std::size_t slot, const std::string& label, const std::string& catalog) {
        ir.at(slot) = {label, catalog};
        pages.home.ring[slot] = puck::irKeys[slot];
    }
};
DialDefaults factoryDial();
} // namespace sim
