#pragma once
#include "ui/theme.h"
#include <nlohmann/json_fwd.hpp>

namespace puck {
struct Settings;
}
namespace page_config {
puck::Settings readDisplay(const nlohmann::json& display, bool timers);
// Read and write just the display.theme object, independently of page actions.
puck::Theme readTheme(const nlohmann::json& value);
nlohmann::json writeTheme(const puck::Theme& theme);
} // namespace page_config
