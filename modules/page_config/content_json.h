#pragma once
#include "ui/actions.h"
#include <nlohmann/json_fwd.hpp>

namespace page_config {
void readContent(nlohmann::json& doc, puck::PageContent& content);
void writeContent(nlohmann::json& doc, const puck::PageContent& content);
} // namespace page_config
