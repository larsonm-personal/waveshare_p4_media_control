#pragma once
#include "shortcuts.h"
#include <nlohmann/json_fwd.hpp>

namespace page_config {
Shortcuts readShortcuts(const nlohmann::json& items, const SceneIds& ids);
nlohmann::json writeShortcuts(const Shortcuts& shortcuts);
} // namespace page_config
