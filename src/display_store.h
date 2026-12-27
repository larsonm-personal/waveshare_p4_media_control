#pragma once
#include "puck.h"

namespace puck {
// Only the six choices editable on the dial. Load overlays the compiled
// settings. A missing record is a successful load or clear.
struct DisplayStore {
    virtual ~DisplayStore() = default;
    virtual bool load(Settings& settings) = 0;
    virtual bool save(const Settings& settings) = 0;
    virtual bool clear() = 0;
};
} // namespace puck
