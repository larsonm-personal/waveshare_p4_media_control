#pragma once
#include "puck.h"
#include <scenes/scene_target.h>
#include <shortcuts.h>
#include <utility>
#include <string>

namespace sim {
// The native trace and ESP-IDF use the same compiled public settings.
struct DialDefaults : sim::SceneSet, page_config::HomeBindings {
    puck::Settings settings;
    puck::PageBindings pages;
    page_config::Shortcuts shortcuts;
    // Owned strings can come from flash or an imported wheel. Index zero is the All off action.
    std::array<std::string, 5> draftPrefixes{};
    void setHomeButton(std::size_t slot, page_config::HomeButton button) {
        page_config::setHomeAction(pages.home, slot, button);
        buttons.at(slot) = std::move(button);
    }
};
DialDefaults factoryDial();
} // namespace sim
