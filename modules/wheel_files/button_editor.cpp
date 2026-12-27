#include "button_editor.h"
#include <equipment_json.h>
#include <scene_config.h>
#include <nlohmann/json.hpp>
#include <utility>

namespace wheel_files {
using Json = nlohmann::json;
Json buttonEditor(Json pages, const Json& sources, const switch_plan::Roles& roles,
                  const ButtonDevices& devices) {
    Json result;
    result["pages"] = std::move(pages);
    result["defaults"] = sim::factorySettings().at("pages");
    result["choices"] = page_config::choices(sim::sceneIds(sources));
    for (const auto& scene : sources)
        result["labels"].push_back({{"id", scene.at("id")}, {"label", scene.at("label")}});

    auto& menu = result["devices"];
    menu["denon"] = equipment_button::describeDenon(devices.denon, devices.receiver);
    // Keep the role list separate from the two choices. Avoid duplicating
    // every role, label and observation for each position on the ring.
    auto targets = Json::array();
    for (size_t i = 0; i < roles.switches.size(); ++i) {
        const auto& role = roles.switches[i];
        if (role.guarded)
            continue;
        const auto state = devices.outlets ? devices.outlets->outlet(i).at(devices.now) : av::Power::unknown;
        targets.push_back({{"id", role.id},
                           {"label", role.label},
                           {"state", state == av::Power::on    ? "On"
                                     : state == av::Power::off ? "Off"
                                                               : "Unavailable"}});
    }
    if (!targets.empty()) {
        menu["home_assistant"] = {{"name", "Home Assistant"},
                                  {"switch", {{"name", "Power"}, {"targets", std::move(targets)}}}};
        for (bool on : {true, false}) {
            auto choice = equipment_button::write({equipment_button::Accessory{"", on}, {}});
            choice.erase("target");
            for (auto slot : page_config::homeSlots)
                result["choices"]["home"][slot].push_back(choice);
        }
    }
    if (!roles.lighting.empty()) {
        auto scenes = Json::array();
        for (const auto& [role, label] : roles.lighting)
            scenes.push_back({{"id", role},
                              {"label", label},
                              {"linked", devices.lighting && devices.lighting->count(role) != 0}});
        auto& ha = menu["home_assistant"];
        ha["name"] = "Home Assistant";
        ha["activate_scene"] = {{"name", "Activate lighting scene"}, {"targets", std::move(scenes)}};
        for (const auto slot : page_config::homeSlots)
            result["choices"]["home"][slot].push_back(
                {{"device", "home_assistant"}, {"action", "activate_scene"}});
    }
    // Transport keys always follow the selected player. Never pin them to a host.
    menu["player"] = {{"name", devices.shield ? "Player / Shield" : "Player"},
                      {"playback", devices.playback},
                      {"navigation", devices.navigation}};
    return result;
}
} // namespace wheel_files
