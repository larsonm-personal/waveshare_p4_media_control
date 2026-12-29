#pragma once
#include "shortcuts.h"
#include <functional>
#include <puck_abi.h>
#include <nlohmann/json.hpp>

namespace page_config {
// Synchronous callbacks live only until finish. Destinations must outlive this batch.
class Actions {
    using Apply = std::function<void(HomeButton)>;
    const SceneIds& ids;
    nlohmann::json request;
    std::vector<Apply> consumers;
    size_t bytes{}, fixed{};

public:
    explicit Actions(const SceneIds& names);
    void add(const nlohmann::json& value, const std::string& path, uint32_t site, Apply use);
    void finish();
};
nlohmann::json writeKey(puck::Key key);
nlohmann::json sceneAction(const std::string& id);
nlohmann::json writeBinding(const HomeButton& button);
} // namespace page_config
