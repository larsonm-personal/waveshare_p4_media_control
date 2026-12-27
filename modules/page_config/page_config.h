#pragma once
#include "shortcuts.h"
#include "ir_button.h"
#include "ui/actions.h"
#include <nlohmann/json_fwd.hpp>
#include <variant>

// Convert just the "pages" value. File handling and device state belong to the host.
namespace page_config {
using puck::homeSlots;
struct Definition {
    puck::PageBindings bindings;
    Shortcuts shortcuts;
    std::array<HomeButton, 4> buttons;
    // Keep fixed IDs for export. The renderer and tap map use only the resolved keys.
    std::array<std::string, puck::sceneKeys.size()> tileIds;
    void bind(size_t slot, HomeButton button);
    equipment_button::Slots equipmentSlots() const;
};
Definition read(const nlohmann::json& pages, const SceneIds& ids = {});
nlohmann::json write(const Definition& pages);
// Accepted strings and equipment bindings per position. IR references come from the saved page.
nlohmann::json choices(const SceneIds& ids = {});
std::string homeLabel(const Definition& pages, size_t slot);
} // namespace page_config
