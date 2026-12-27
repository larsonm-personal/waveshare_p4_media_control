#pragma once
#include "equipment_button.h"
#include "ir_binding.h"
#include "ui/actions.h"
#include <algorithm>
#include <map>
#include <optional>
#include <string_view>
#include <string>
#include <variant>
#include <vector>

namespace page_config {
// Keep the ID for edits and storage. The key is resolved once for this wheel.
struct SceneLink {
    std::string id;
    puck::Key key = puck::Key::none;
};
using SceneIds = std::vector<std::string>;
// Resolve against the installed key map at press time. Never save a transport command here.
struct HandsetPress {
    std::string role, button;
};
using HomeButton =
    std::variant<puck::Key, SceneLink, HandsetPress, ir_button::Button, equipment_button::Button>;

// A scene owns only its explicit changes. A missing slot inherits the base
// action, while an explicit Key::none hides it.
struct SceneHome {
    std::map<size_t, HomeButton> ring;
    std::optional<puck::Key> center, fullRemote;
};

inline void setHomeAction(puck::PageBindings::Ring& home, size_t slot, const HomeButton& button) {
    using puck::Key;
    if (const auto* equipment = std::get_if<equipment_button::Button>(&button)) {
        home.ring.at(slot) = puck::equipmentKeys.at(slot);
        home.labels[slot] = equipment->caption();
    } else if (const auto* press = std::get_if<HandsetPress>(&button)) {
        home.ring.at(slot) = puck::equipmentKeys.at(slot);
        home.labels[slot] = press->button;
    } else if (std::holds_alternative<ir_button::Button>(button)) {
        home.ring.at(slot) = puck::irKeys.at(slot);
        home.labels[slot].clear(); // Only a host with an IR handler presents this button.
    } else {
        const auto* link = std::get_if<SceneLink>(&button);
        home.ring.at(slot) = link ? link->key : std::get<Key>(button);
        home.labels[slot].clear();
    }
}

// Both JSON imports and compiled firmware defaults retain the same typed actions.
struct HomeBindings {
    std::array<HomeButton, 4> buttons;
    // Simple keys live in PageBindings. Keep only actions with arguments here.
    std::map<size_t, HomeButton> favorites;
    std::map<std::string, SceneHome, std::less<>> byScene;

    const equipment_button::Button* equipmentAt(size_t slot) const {
        return std::get_if<equipment_button::Button>(&buttons.at(slot));
    }

    const SceneHome* findHome(std::string_view id) const {
        const auto item = byScene.find(id);
        return item != byScene.end() ? &item->second : nullptr;
    }

    std::string_view layoutId(std::string_view id) const { return findHome(id) ? id : std::string_view{}; }

    const HomeButton& buttonAt(size_t slot, const SceneHome* changes) const {
        if (changes) {
            const auto item = changes->ring.find(slot);
            if (item != changes->ring.end())
                return item->second;
        }
        return buttons.at(slot);
    }
};
} // namespace page_config
