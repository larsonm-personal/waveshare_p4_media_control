#pragma once
#include "home_bindings.h"
#include <cstdint>
#include <vector>

namespace page_config {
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

} // namespace page_config
