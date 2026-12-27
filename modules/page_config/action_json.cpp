#include "action_json.h"
#include "equipment_json.h"
#include "home_actions.h"
#include <remote_id.h>
#include "ir_button.h"
#include <algorithm>
#include <array>
#include <nlohmann/json.hpp>
#include <stdexcept>

namespace page_config {
using Json = nlohmann::json;
using puck::Key;
namespace {
// Page IDs are local destinations. Player commands never enter this table.
struct Destination {
    const char* id = "";
    Key key = Key::none;
};
constexpr std::array<Destination, 6> destinations{{{"home", Key::home},
                                                   {"favorites", Key::favorites},
                                                   {"scenes", Key::scenes},
                                                   {"settings", Key::settings},
                                                   {"handsets", Key::fullRemote},
                                                   {"keypad", Key::playerKeypad}}};
constexpr std::array commands{Key::pageBack, Key::navHome,  Key::navBack, Key::navUp,      Key::navDown,
                              Key::navLeft,  Key::navRight, Key::select,  Key::handsetZoom};
size_t handsetRole(const Json& value, const std::string& path) {
    const auto& roles = puck::handsetRoles;
    if (value.contains("role")) {
        const auto role = std::find(roles.begin(), roles.end(), value.at("role"));
        if (role != roles.end())
            return role - roles.begin();
    }
    throw std::runtime_error("Expected a handset role at " + path + ".role");
}
} // namespace

SceneLink readScene(const Json& value, const std::string& path, const SceneIds& ids) {
    if (!value.contains("action") || value.at("action") != "scene.select")
        throw std::runtime_error("Expected scene.select at " + path + ".action");
    if (value.size() != 2 || !value.contains("scene") || !value.at("scene").is_string())
        throw std::runtime_error("Expected a scene ID at " + path + ".scene");
    const auto& id = value.at("scene").get_ref<const std::string&>();
    const auto found = std::find(ids.begin(), ids.end(), id);
    if (found == ids.end())
        throw std::runtime_error("Unknown scene ID at " + path + ".scene");
    return {id, puck::sceneKeys.at(found - ids.begin())};
}

Key readKey(const Json& value, const std::string& path) {
    if (value.is_string()) {
        if (auto key = puck::namedAction(value.get_ref<const std::string&>()))
            return *key;
    }
    if (value.contains("action")) {
        const auto& action = value.at("action");
        if (action == "handset.open" && value.size() == 2)
            return puck::handsetKeys[handsetRole(value, path)];
        if (action == "page.open") {
            if (value.size() == 2 && value.contains("page")) {
                const auto& page = value.at("page");
                const auto dest = std::find_if(destinations.begin(), destinations.end(),
                                               [&](const auto& item) { return page == item.id; });
                if (dest != destinations.end())
                    return dest->key;
            }
            throw std::runtime_error("Expected a known page ID at " + path + ".page");
        }
        if (value.size() == 1) {
            const auto command = std::find_if(commands.begin(), commands.end(),
                                              [&](Key key) { return action == actionText(key); });
            if (command != commands.end())
                return *command;
        }
    }
    throw std::runtime_error("Unknown button action at " + path);
}

Json writeKey(Key key) {
    if (const auto i = puck::handsetSlot(key); i < puck::handsetRoles.size())
        return {{"action", "handset.open"}, {"role", puck::handsetRoles[i]}};
    const auto dest = std::find_if(destinations.begin(), destinations.end(),
                                   [key](const auto& item) { return item.key == key; });
    if (dest != destinations.end())
        return {{"action", "page.open"}, {"page", dest->id}};
    if (std::find(commands.begin(), commands.end(), key) != commands.end())
        return {{"action", actionText(key)}};
    if (const auto* text = actionText(key))
        return text;
    throw std::logic_error("Unsupported button in page definition.");
}

Json sceneAction(const std::string& id) {
    return {{"action", "scene.select"}, {"scene", id}};
}

HomeButton readBinding(const Json& value, const std::string& path, const SceneIds& ids, BindingSite site) {
    if (value.contains("action") && value.at("action") == "handset.press") {
        const auto role = handsetRole(value, path);
        if (value.size() != 3 || !value.contains("button") || !value.at("button").is_string())
            throw std::runtime_error("Expected just a handset role and button at " + path);
        const auto& id = value.at("button").get_ref<const std::string&>();
        if (!image_remote::validId(id))
            throw std::runtime_error("Invalid button ID at " + path + ".button");
        return HandsetPress{puck::handsetRoles[role], id};
    }
    if (value.contains("ir"))
        return ir_button::read(value, path);
    if (value.contains("device"))
        return equipment_button::read(value, path);
    if (value.contains("action") && value.at("action") == "scene.select")
        return readScene(value, path, ids);
    const auto key = readKey(value, path);
    if (site == BindingSite::shortcut &&
        (key == Key::pageBack || key == Key::home || key == Key::fullRemote ||
         puck::handsetSlot(key) < puck::handsetKeys.size()))
        return key;
    if (std::find(homeKeys.begin(), homeKeys.end(), key) == homeKeys.end())
        throw std::runtime_error("Action not available at " + path);
    return key;
}

Json writeBinding(const HomeButton& button) {
    if (const auto* ir = std::get_if<ir_button::Button>(&button))
        return ir_button::write(*ir);
    if (const auto* equipment = std::get_if<equipment_button::Button>(&button))
        return equipment_button::write(*equipment);
    if (const auto* link = std::get_if<SceneLink>(&button))
        return sceneAction(link->id);
    if (const auto* press = std::get_if<HandsetPress>(&button))
        return {{"action", "handset.press"}, {"role", press->role}, {"button", press->button}};
    return writeKey(std::get<Key>(button));
}
} // namespace page_config
