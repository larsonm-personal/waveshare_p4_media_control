#pragma once
#include "shortcuts.h"
#include <nlohmann/json_fwd.hpp>

namespace page_config {
puck::Key readKey(const nlohmann::json& value, const std::string& path);
nlohmann::json writeKey(puck::Key key);
SceneLink readScene(const nlohmann::json& value, const std::string& path, const SceneIds& ids);
nlohmann::json sceneAction(const std::string& id);
enum class BindingSite { ring, shortcut };
HomeButton readBinding(const nlohmann::json& value, const std::string& path, const SceneIds& ids,
                       BindingSite site);
nlohmann::json writeBinding(const HomeButton& button);
} // namespace page_config
