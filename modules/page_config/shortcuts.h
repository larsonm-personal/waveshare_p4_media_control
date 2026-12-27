#pragma once
#include "equipment_button.h"
#include "ir_binding.h"
#include "ui/actions.h"
#include <algorithm>
#include <cstdint>
#include <string>
#include <variant>
#include <vector>

namespace page_config {
// Host-independent actions. A shortcut owns its binding, never a Home position.
// Keep the ID for edits and storage. The key is resolved once for this wheel.
struct SceneLink {
    std::string id;
    puck::Key key = puck::Key::none;
};
using SceneIds = std::vector<std::string>;
using HomeButton = std::variant<puck::Key, SceneLink, ir_button::Button, equipment_button::Button>;

struct Trigger {
    std::uint8_t usage = 0;
    bool ctrl = false; // Exactly one of Ctrl (true) or Alt (false).
    bool shift = false;
    bool operator==(const Trigger& other) const {
        return usage == other.usage && ctrl == other.ctrl && shift == other.shift;
    }
};

struct Shortcut {
    Trigger trigger;
    HomeButton bind;
};
using Shortcuts = std::vector<Shortcut>;

inline Shortcuts::const_iterator findShortcut(const Shortcuts& shortcuts, Trigger trigger) {
    return std::find_if(shortcuts.begin(), shortcuts.end(),
                        [&](const Shortcut& shortcut) { return shortcut.trigger == trigger; });
}
} // namespace page_config
