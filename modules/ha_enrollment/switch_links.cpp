#include "switch_links.h"
#include <set>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace ha_enrollment {
static bool validEntity(std::string_view id, std::string_view prefix) {
    return id.size() > prefix.size() && id.size() <= 128 && id.substr(0, prefix.size()) == prefix &&
           id.find_first_not_of("abcdefghijklmnopqrstuvwxyz0123456789_", prefix.size()) ==
               std::string_view::npos;
}

bool validSwitchId(std::string_view id) {
    return validEntity(id, "switch.");
}

bool validAccessoryId(std::string_view id) {
    return validSwitchId(id) || validEntity(id, "light.");
}

SwitchLinks resolveSwitchLinks(const std::vector<switch_plan::Switch>& switches,
                               const nlohmann::json& homeAssistant) {
    SwitchLinks result;
    result.entities.resize(switches.size());
    if (!homeAssistant.is_object())
        throw std::runtime_error("Expected a home_assistant object.");
    if (!homeAssistant.contains("switches"))
        return result;
    const auto& links = homeAssistant.at("switches");
    if (!links.is_object())
        throw std::runtime_error("Expected an object at home_assistant.switches.");

    // A wheel import can leave private links for roles no longer present.
    // Never look up an outlet by position in the observer's subwoofers list.
    result.unused = links.size();
    std::set<std::string> assigned;
    for (std::size_t slot = 0; slot < switches.size(); ++slot) {
        const auto& role = switches[slot];
        const auto it = links.find(role.id);
        if (it == links.end())
            continue;
        const auto entity = it->find("entity_id");
        const auto* id = entity == it->end() ? nullptr : entity->get_ptr<const std::string*>();
        if (!id || !(role.guarded ? validSwitchId(*id) : validAccessoryId(*id)))
            throw std::runtime_error("Invalid Home Assistant entity_id for " + role.label + ".");
        if (!assigned.insert(*id).second)
            throw std::runtime_error("Duplicate Home Assistant switch assignment for " + role.label + ".");
        result.entities[slot] = *id;
        --result.unused;
    }
    return result;
}
bool validRemoteId(std::string_view id) {
    return validEntity(id, "remote.") || validEntity(id, "infrared.");
}
bool validSceneId(std::string_view id) {
    return validEntity(id, "scene.");
}

SceneLinks lightingLinks(const Roles& roles, const nlohmann::json& account) {
    SceneLinks result;
    if (!account.contains("lighting_scenes"))
        return result;
    const auto& links = account.at("lighting_scenes");
    if (!links.is_object())
        throw std::runtime_error("Expected lighting scene assignments.");
    std::set<std::string> assigned;
    for (const auto& [role, link] : links.items()) {
        if (!roles.lighting.count(role))
            continue; // A stored account can outlive a public role.
        const auto id = link.at("entity_id").get<std::string>();
        if (!validSceneId(id) || !assigned.insert(id).second)
            throw std::runtime_error("Choose distinct lighting scenes.");
        result.emplace(role, id);
    }
    return result;
}

void checkAssignments(const Roles& roles, nlohmann::json& assignments) {
    if (!assignments.is_object() || !assignments.contains("switches"))
        throw std::runtime_error("Expected switch assignments.");
    for (auto& [name, links] : assignments.items()) {
        if ((name != "switches" && name != "lighting_scenes") || !links.is_object())
            throw std::runtime_error("Unknown assignment group.");
        for (auto it = links.begin(); it != links.end();) {
            if (!it->is_object() || it->size() != 1 || !it->at("entity_id").is_string())
                throw std::runtime_error("Expected a single entity ID.");
            if (it->at("entity_id") == "")
                it = links.erase(it);
            else
                ++it;
        }
    }
    if (resolveSwitchLinks(roles.switches, assignments).unused ||
        (assignments.contains("lighting_scenes") &&
         lightingLinks(roles, assignments).size() != assignments.at("lighting_scenes").size()))
        throw std::runtime_error("Unknown Home Assistant role.");
}
} // namespace ha_enrollment
