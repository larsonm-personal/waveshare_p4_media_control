#pragma once
#include <switch_plan.h>
#include <nlohmann/json_fwd.hpp>
#include <string_view>

namespace ha_enrollment {
// Indexed like the public switch plan. An empty slot has no assignment.
struct SwitchLinks {
    std::vector<std::string> entities;
    std::size_t unused = 0;
};

bool validSwitchId(std::string_view id);
bool validAccessoryId(std::string_view id);
bool validSceneId(std::string_view id);
bool validRemoteId(std::string_view id);
using Roles = switch_plan::Roles;
using SceneLinks = std::map<std::string, std::string>;
SceneLinks lightingLinks(const Roles& roles, const nlohmann::json& account);
// Validate one complete private assignment map from Webmin or USB. Strip blank links.
void checkAssignments(const Roles& roles, nlohmann::json& assignments);
SwitchLinks resolveSwitchLinks(const std::vector<switch_plan::Switch>& switches,
                               const nlohmann::json& homeAssistant);
} // namespace ha_enrollment
