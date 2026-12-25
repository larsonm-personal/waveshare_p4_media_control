#include "scene_config.h"
#include <map>
#include <algorithm>
#include <stdexcept>
#include <utility>
#include <nlohmann/json.hpp>

namespace sim {
namespace {
const std::array<std::string, 5> keys{"off", "disc", "shield", "roku", "phone"};

Millis bounded(const Json& obj, const char* key, int lo, int hi) {
    const auto& v = obj.at(key);
    if (!v.is_number_integer() || v < lo || v > hi)
        throw std::runtime_error(std::string("Invalid config value for ") + key);
    return v.get<Millis>();
}

Scene sceneName(const Json& field, const std::string& path) {
    if (field.is_string()) {
        if (auto scene = sceneFromKey(field.get_ref<const std::string&>())) return *scene;
    }
    throw std::runtime_error("Invalid " + path);
}

av::Goal goal(const Json& field, const std::string& path) {
    if (field == "on") return av::Goal::on;
    if (field == "off") return av::Goal::off;
    if (field == "leave") return av::Goal::leave;
    throw std::runtime_error("Invalid " + path);
}

std::string route(const Json& field, const std::string& path) {
    if (field.is_string()) {
        const auto& s = field.get_ref<const std::string&>();
        if (s.size() <= 64 && s.find_first_not_of(' ') != std::string::npos &&
            std::none_of(s.begin(), s.end(), [](unsigned char c) { return c < 32 || c == 127; })) {
            if (auto input = denon::inputFromName(s)) return denon::name(*input);
            return s; // The offline simulator also accepts custom route names.
        }
    }
    throw std::runtime_error("Invalid " + path);
}

std::vector<AudioTarget> audioTargets(const Json& settings, const std::string& path) {
    // Apply the listening mode first. It can change which controls are available.
    static constexpr struct { const char* key; const char* label; } options[] = {
        {"mode","Sound mode"}, {"loudness","Loudness"}, {"compression","Compression"},
        {"dynamic-eq","Dynamic EQ"}, {"dynamic-volume","Dynamic Volume"}
    };
    if (!settings.is_object()) throw std::runtime_error("Expected an object at " + path);
    std::vector<AudioTarget> result;
    for (const auto& option : options) {
        if (!settings.contains(option.key)) continue;
        const auto& value = settings.at(option.key);
        const auto parsed = denon::parseSetting(option.key, value.is_string() ? value.get<std::string>() : "");
        if (!parsed) throw std::runtime_error("Invalid " + path + "." + option.key);
        result.push_back({option.label, *parsed});
    }
    if (settings.size() != result.size())
        throw std::runtime_error("Unknown setting in " + path);
    return result;
}

SceneTarget parseTarget(const Json& demo, size_t index, bool legacy) {
    using av::Goal;
    const auto& key = keys[index];
    const auto scene = static_cast<Scene>(index);
    if (legacy) {
        if (scene == Scene::off) return {{Goal::off, Goal::off, {}, false}, Scene::off};
        const auto input = route(demo.at("inputs").at(key), "demo.inputs." + key);
        return {{Goal::on, scene == Scene::phone ? Goal::off : Goal::on, input, true}, scene};
    }
    const auto& t = demo.at("targets").at(key);
    const auto path = "demo.targets." + key + ".";
    const auto receiver = goal(t.at("receiver"), path + "receiver");
    const auto tv = goal(t.at("tv"), path + "tv");
    const auto input = t.contains("input") ? route(t.at("input"), path + "input") : "";
    if (!t.at("sound").is_boolean()) throw std::runtime_error("Invalid " + path + "sound");
    const bool sound = t.at("sound");
    const auto playback = t.at("playback") == "none" ? Scene::off : sceneName(t.at("playback"), path + "playback");
    std::vector<AudioTarget> audio;
    if (t.contains("audio")) audio = audioTargets(t.at("audio"), path + "audio");
    if (receiver != Goal::on && (!input.empty() || sound || !audio.empty()))
        throw std::runtime_error(path + "receiver must be on for input, sound or audio settings");
    if (scene == Scene::off && (receiver != Goal::off || tv != Goal::off || playback != Scene::off))
        throw std::runtime_error("Invalid demo.targets.off");
    return {{receiver, tv, input, sound}, playback, std::move(audio)};
}
} // namespace

std::optional<Scene> sceneFromKey(const std::string& key) {
    const auto it = std::find(keys.begin(), keys.end(), key);
    if (it == keys.end()) return {};
    return static_cast<Scene>(it - keys.begin());
}

Config parseConfig(const Json& doc) {
    const auto version = bounded(doc, "version", 1, 2);
    Config c{};
    const auto& display = doc.at("display");
    c.policy.darkAfter = 1000 * bounded(display, "dark_after_seconds", 1, 3600);
    c.policy.sleepAfter = 60000 * bounded(display, "deep_sleep_after_minutes", 1, 1440);
    if (c.policy.sleepAfter < c.policy.darkAfter) throw std::runtime_error("Deep sleep precedes screen timeout.");
    const auto& subs = doc.at("subwoofers");
    c.timing.onDelay = bounded(subs, "on_delay_ms", 0, 60000);
    c.timing.offLead = bounded(subs, "off_lead_ms", 0, 60000);
    if (doc.contains("scene_worker")) {
        const auto& worker = doc.at("scene_worker");
        if (!worker.is_object()) throw std::runtime_error("Expected an object at scene_worker.");
        if (worker.contains("max_attempts"))
            c.timing.maxAttempts = static_cast<unsigned>(bounded(worker, "max_attempts", 1, 20));
        if (worker.contains("timeout_ms"))
            c.timing.timeout = bounded(worker, "timeout_ms", 125, 60000);
    }
    const auto& demo = doc.at("demo");
    c.initial = sceneName(demo.at("initial_scene"), "demo.initial_scene");
    for (size_t i = 0; i < keys.size(); ++i)
        c.targets[i] = parseTarget(demo, i, version == 1);
    return c;
}

// Build version 2 from the same validated values the simulator uses. Allowlist
// fields here so future account or device settings cannot leak into exports.
Json sceneSettings(const Json& doc) {
    const auto cfg = parseConfig(doc);
    Json settings{
        {"version", 2},
        {"display", {{"dark_after_seconds", cfg.policy.darkAfter / 1000},
                     {"deep_sleep_after_minutes", cfg.policy.sleepAfter / 60000}}},
        {"subwoofers", {{"on_delay_ms", cfg.timing.onDelay}, {"off_lead_ms", cfg.timing.offLead}}},
        {"scene_worker", {{"timeout_ms", cfg.timing.timeout}, {"max_attempts", cfg.timing.maxAttempts}}},
        {"demo", {{"initial_scene", keys[static_cast<size_t>(cfg.initial)]}}}
    };
    auto text = [](av::Goal goal) {
        return goal == av::Goal::on ? "on" : goal == av::Goal::off ? "off" : "leave";
    };
    for (size_t i = 0; i < keys.size(); ++i) {
        const auto& target = cfg.targets[i];
        const auto& room = target.equipment;
        auto& item = settings["demo"]["targets"][keys[i]];
        item = {{"receiver", text(room.receiver)}, {"tv", text(room.tv)}, {"sound", room.sound},
                {"playback", target.playback == Scene::off ? "none" : keys[static_cast<size_t>(target.playback)]}};
        if (!room.input.empty()) item["input"] = room.input;
        // parseConfig accepts only named audio options and known string values.
        if (!target.audio.empty()) item["audio"] = doc.at("demo").at("targets").at(keys[i]).at("audio");
    }
    return settings;
}

Json shareableSettings(const Json& doc) {
    auto settings = sceneSettings(doc);
    std::map<std::string, std::string> aliases;
    for (auto& item : settings["demo"]["targets"]) {
        if (!item.contains("input")) continue;
        auto& input = item["input"].get_ref<std::string&>();
        if (denon::inputFromName(input)) continue;
        auto& alias = aliases[input];
        if (alias.empty()) alias = "Custom input " + std::to_string(aliases.size());
        input = alias;
    }
    return settings;
}

Json replaceScenes(Json local, const Json& settings) {
    // Clear optional fields first so an omitted input or audio preference
    // does not inherit an old value. Keep unrelated settings in the local file.
    Json clear;
    if (local.contains("version") && local["version"] == 1) clear["demo"]["inputs"] = nullptr;
    for (const auto& key : keys)
        clear["demo"]["targets"][key] = {{"input", nullptr}, {"audio", nullptr}};
    local.merge_patch(clear);
    local.merge_patch(sceneSettings(settings));
    return local;
}
} // namespace sim
