#pragma once
#include "ui/actions.h"
#include <nlohmann/json_fwd.hpp>

namespace page_config {
// Separate the shapes from the actions, then check occupancy using the resolved buttons.
nlohmann::json takeRegions(nlohmann::json& pages);
void readRegions(nlohmann::json regions, puck::PageBindings& bindings);
void writeRegions(nlohmann::json& pages, const puck::PageBindings& bindings);
std::string caption(const nlohmann::json& value, const std::string& path);
void readList(nlohmann::json& page, const std::string& path, puck::ui::ListLayout& layout);
nlohmann::json writeList(const puck::ui::ListLayout& layout);
} // namespace page_config
