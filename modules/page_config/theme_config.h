#pragma once
#include "ui/theme.h"
#include <nlohmann/json_fwd.hpp>

namespace page_config {
// Read and write just the display.theme object, independently of page actions.
puck::Theme readTheme(const nlohmann::json& theme);
nlohmann::json writeTheme(const puck::Theme& theme);
} // namespace page_config
