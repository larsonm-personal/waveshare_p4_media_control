#include "switch_action.h"
#include <switch_links.h>
#include "http.h"
#include <nlohmann/json.hpp>

namespace sim {
ha::Outcome sendSwitch(const Server& server, const ha::SwitchAction& action,
                       const std::function<void()>& onSent) {
    if (!ha_enrollment::validAccessoryId(action.entity))
        return ha::Outcome::stopEntity;
    std::wstring path =
        ha_enrollment::validSwitchId(action.entity) ? L"/api/services/switch/" : L"/api/services/light/";
    path += action.on ? L"turn_on" : L"turn_off";
    return ha_http::request(server, path, action.entity, Json{{"entity_id", action.entity}}.dump(), onSent)
        .outcome;
}
} // namespace sim
