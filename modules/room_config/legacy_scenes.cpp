#include "legacy_scenes.h"
#include <algorithm>
#include <stdexcept>
#include <utility>
#include <nlohmann/json.hpp>

namespace sim {
namespace {
// Older files used a fixed permutation of four positions under display.
struct ButtonGroup {
    const char* field{};
    std::array<const char*, 4> slots;
    std::array<const char*, 4> names;
    puck::ButtonSet keys;

    puck::ButtonSet read(const Json& display) const {
        if (!display.contains(field))
            return keys;
        const auto& values = display.at(field);
        const auto path = std::string("display.") + field;
        if (!values.is_object() || values.size() != slots.size())
            throw std::runtime_error("Expected four positions at " + path);
        puck::ButtonSet result{};
        for (size_t i = 0; i < slots.size(); ++i) {
            const auto pos = values.find(slots[i]);
            if (pos == values.end())
                throw std::runtime_error("Missing " + path + "." + slots[i]);
            if (!pos->is_string())
                throw std::runtime_error("Invalid " + path + "." + slots[i]);
            auto name = pos->get<std::string>();
            // Older layouts put play on the ring. That position now opens Scenes.
            if (name == "play")
                name = "scenes";
            const auto action = std::find(names.begin(), names.end(), name);
            if (action == names.end())
                throw std::runtime_error("Invalid " + path + "." + slots[i]);
            const auto key = keys[action - names.begin()];
            if (std::find(result.begin(), result.end(), key) != result.end())
                throw std::runtime_error("Duplicate assignment at " + path + "." + slots[i]);
            result[i] = key;
        }
        return result;
    }
};

constexpr ButtonGroup playerButtons{"player_buttons",
                                    {"top", "right", "bottom", "left"},
                                    {"mute", "next", "scenes", "previous"},
                                    puck::playerKeys};
constexpr ButtonGroup sceneButtons{"scene_buttons",
                                   {"top_left", "top_right", "bottom_left", "bottom_right"},
                                   {"disc", "shield", "roku", "phone"},
                                   puck::sceneKeys};

// Versions 1 and 2 ordered the tiles separately from the equipment.
Json orderedScenes(const Json& doc, bool inputsOnly) {
    if (doc.contains("scenes"))
        throw std::runtime_error("Use version 3 or 4 for a scenes array.");
    const auto& demo = doc.at("demo");
    if (!inputsOnly) {
        const auto& off = demo.at("targets").at("off");
        if (off.at("receiver") != "off" || off.at("tv") != "off" || off.at("sound") != false ||
            (off.at("playback") != "off" && off.at("playback") != "none") || off.contains("input") ||
            (off.contains("audio") && (!off.at("audio").is_object() || !off.at("audio").empty())))
            throw std::runtime_error("Invalid demo.targets.off");
    }
    Json scenes = Json::array();
    for (const auto button : sceneButtons.read(doc.at("display"))) {
        const auto index = puck::sceneSlot(button);
        const auto* id = sceneButtons.names[index];
        const auto player = static_cast<Scene>(index + 1);
        Json item = inputsOnly ? Json{{"receiver", "on"},
                                      {"tv", player == Scene::phone ? "off" : "on"},
                                      {"input", demo.at("inputs").at(id)},
                                      {"sound", true},
                                      {"playback", id}}
                               : demo.at("targets").at(id);
        item["id"] = id;
        item["label"] = name(player);
        scenes.push_back(std::move(item));
    }
    return scenes;
}
} // namespace

void readLegacyButtons(Config& cfg, const Json& doc, const Json& display) {
    if (!display.contains(playerButtons.field))
        return;
    if (doc.contains("pages"))
        throw std::runtime_error("Use pages or the older display.player_buttons, not both.");
    cfg.pages.bindings.home.ring = playerButtons.read(display);
}

// Freeze the old two-plug meaning even when a new build changes the factory room.
Json migrateScenes(const Json& doc, unsigned version) {
    auto scenes = version == 3 ? doc.at("scenes") : orderedScenes(doc, version == 1);
    for (auto& item : scenes) {
        if (!item.at("sound").is_boolean() || item.contains("before") || item.contains("after_route"))
            throw std::runtime_error("Expected a legacy sound flag without switch groups.");
        if (item.at("sound") == true) {
            if (item.at("receiver") != "on")
                throw std::runtime_error("Receiver must be on for sound.");
            item["after_route"] = {"audio_on"};
        } else {
            item["before"] = {"audio_off"};
        }
        item.erase("sound");
    }
    const auto& delays = doc.at("subwoofers");
    Json plan{{"version", 4}, {"scenes", std::move(scenes)}};
    plan["switches"] = {{"sub_a", {{"label", "Plug A"}, {"via", "home_assistant"}, {"feedback", "state"}}},
                        {"sub_b", {{"label", "Plug B"}, {"via", "home_assistant"}, {"feedback", "state"}}}};
    plan["subscenes"]["audio_on"] = {{"label", "Audio on"},
                                     {"set", {{"sub_a", "on"}, {"sub_b", "on"}}},
                                     {"receiver_on_ms", delays.at("on_delay_ms")}};
    plan["subscenes"]["audio_off"] = {{"label", "Audio off"}, {"set", {{"sub_a", "off"}, {"sub_b", "off"}}}};
    plan["receiver_guard"] = {{"before_power_change", "audio_off"},
                              {"off_lead_ms", delays.at("off_lead_ms")}};
    plan["new_scene_defaults"]["after_route"] = {"audio_on"};
    plan["all_off"]["before"] = {"audio_off"};
    return plan;
}
} // namespace sim
