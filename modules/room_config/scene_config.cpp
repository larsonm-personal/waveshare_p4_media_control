#include "scene_config.h"
#include <private_ir.h>
#include "scene_properties.h"
#include <image_remote.h>
#include "legacy_scenes.h"
#include <switch_config.h>
#include "page_config.h"
#include "theme_config.h"
#include <ui/navigation.h>
#include <ui/radial.h>
#include <algorithm>
#include <cmath>
#include <map>
#include <stdexcept>
#include <utility>
#include <nlohmann/json.hpp>

namespace sim {
namespace {
const std::array<std::string, 5> players{"none", "disc", "shield", "roku", "phone"};

unsigned bounded(const Json& obj, const char* key, int lo, int hi) {
    const auto& v = obj.at(key);
    if (!v.is_number_integer() || v < lo || v > hi)
        throw std::runtime_error(std::string("Invalid config value for ") + key);
    return v.get<unsigned>();
}

bool displayFlag(const Json& display, const char* key, bool fallback) {
    const auto it = display.find(key);
    if (it == display.end())
        return fallback;
    if (!it->is_boolean())
        throw std::runtime_error(std::string("Expected true or false at display.") + key);
    return it->get<bool>();
}

DemoVolume volumeRange(const Json& demo) {
    DemoVolume range;
    if (!demo.contains("volume"))
        return range;
    const auto& limits = demo.at("volume");
    if (!limits.is_object())
        throw std::runtime_error("Expected an object at demo.volume");
    for (const auto& [field, value] : limits.items()) {
        if (field != "min_db" && field != "max_db")
            throw std::runtime_error("Unknown setting in demo.volume");
        if (!value.is_number())
            throw std::runtime_error("Expected a number at demo.volume." + field);
        const double db = value.get<double>();
        if (db < -80 || db > 0 || std::round(db * 2) != db * 2)
            throw std::runtime_error("Expected -80 to 0 in 0.5 dB steps at demo.volume." + field);
        if (field == "min_db")
            range.minDb = db;
        else
            range.maxDb = db;
    }
    if (range.minDb >= range.maxDb)
        throw std::runtime_error("demo.volume.min_db must be below max_db");
    return range;
}

Scene playback(const Json& field, const std::string& path) {
    if (field == "off")
        return Scene::off; // Older files also allowed this spelling.
    if (!field.is_string())
        throw std::runtime_error("Invalid " + path);
    const auto it = std::find(players.begin(), players.end(), field.get_ref<const std::string&>());
    if (it == players.end())
        throw std::runtime_error("Invalid " + path);
    return static_cast<Scene>(it - players.begin());
}

av::Goal goal(const Json& field, const std::string& path) {
    if (field == "on")
        return av::Goal::on;
    if (field == "off")
        return av::Goal::off;
    if (field == "leave")
        return av::Goal::leave;
    throw std::runtime_error("Invalid " + path);
}

std::string shortText(const Json& field, const std::string& path) {
    if (field.is_string()) {
        const auto& s = field.get_ref<const std::string&>();
        if (s.size() <= 64 && s.find_first_not_of(' ') != std::string::npos &&
            std::none_of(s.begin(), s.end(), [](unsigned char c) { return c < 32 || c == 127; }))
            return s;
    }
    throw std::runtime_error("Invalid " + path);
}

std::string route(const Json& field, const std::string& path) {
    auto s = shortText(field, path);
    if (auto input = denon::inputFromName(s))
        return denon::name(*input);
    return s; // The offline simulator also accepts custom route names.
}

std::vector<AudioTarget> audioTargets(const Json& settings, const std::string& path) {
    if (!settings.is_object())
        throw std::runtime_error("Expected an object at " + path);
    std::vector<AudioTarget> result;
    for (const auto& option : audioOptions) {
        if (!settings.contains(option.key))
            continue;
        const auto& value = settings.at(option.key);
        const auto parsed =
            denon::parseSetting(option.key, value.is_string() ? value.get<std::string>() : "");
        if (!parsed)
            throw std::runtime_error("Invalid " + path + "." + option.key);
        result.push_back({option.label, *parsed});
    }
    if (settings.size() != result.size())
        throw std::runtime_error("Unknown setting in " + path);
    return result;
}

void readTarget(SceneTarget& target, const Json& t, const std::string& path) {
    auto& equipment = target.equipment;
    equipment.receiver = goal(t.at("receiver"), path + "receiver");
    equipment.tv = goal(t.at("tv"), path + "tv");
    if (t.contains("input"))
        equipment.input = route(t.at("input"), path + "input");
    target.playback = playback(t.at("playback"), path + "playback");
    if (t.contains("audio"))
        target.audio = audioTargets(t.at("audio"), path + "audio");
    if (equipment.receiver != av::Goal::on && (!equipment.input.empty() || !target.audio.empty()))
        throw std::runtime_error(path + "receiver must be on for input or audio settings");
}

// The editor keeps these references. Only the worker needs the expanded lists.
constexpr const char* planSections[] = {"properties", "switches",       "lighting_scenes",
                                        "subscenes",  "receiver_guard", "new_scene_defaults",
                                        "all_off"};

Json sceneDocument(const Json& doc, unsigned version) {
    if (version < 4) {
        for (const auto key : planSections)
            if (doc.contains(key))
                throw std::runtime_error("Named switches and properties require version 4.");
        return migrateScenes(doc, version);
    }
    if (doc.contains("subwoofers"))
        throw std::runtime_error("Version 4 uses named switches.");
    Json result{{"version", 4}, {"scenes", doc.at("scenes")}};
    for (const auto key : planSections)
        if (doc.contains(key))
            result[key] = doc.at(key);
    return result;
}
} // namespace

size_t Config::sceneIndex(std::string_view id) const {
    const auto found =
        std::find_if(targets.begin(), targets.end(), [id](const auto& target) { return target.id == id; });
    if (found != targets.end())
        return static_cast<size_t>(found - targets.begin());
    throw std::runtime_error("Unknown scene ID. Use off or an ID from scenes.");
}

Settings displayOptions(const Json& doc) {
    Settings settings;
    if (!doc.contains("display"))
        return settings;
    const auto& display = doc.at("display");
    if (!display.is_object())
        throw std::runtime_error("Expected an object at display.");
    settings.elapsed = displayFlag(display, "elapsed_time", settings.elapsed);
    settings.volumeRing = displayFlag(display, "volume_ring", settings.volumeRing);
    settings.showAudio = displayFlag(display, "show_audio", settings.showAudio);
    settings.showVideo = displayFlag(display, "show_video", settings.showVideo);
    if (display.contains("remote_min_button_px"))
        settings.remoteMinButtonPx = bounded(display, "remote_min_button_px", 1, puck::ui::diameter);
    if (display.contains("theme"))
        settings.theme = page_config::readTheme(display.at("theme"));
    return settings;
}

static void readWorker(Config& c, const Json& doc) {
    if (doc.contains("scene_worker")) {
        const auto& worker = doc.at("scene_worker");
        if (!worker.is_object())
            throw std::runtime_error("Expected an object at scene_worker.");
        if (worker.contains("max_attempts"))
            c.timing.maxAttempts = bounded(worker, "max_attempts", 1, 20);
        if (worker.contains("timeout_ms"))
            c.timing.timeout = bounded(worker, "timeout_ms", 125, 60000);
    }
}

void validateRemoteSettings(const Json& doc) {
    if (doc.contains("remotes"))
        image_remote::validateSelections(doc.at("remotes"));
    if (doc.contains("roku_ir")) {
        const auto& ir = doc.at("roku_ir");
        image_remote::validateIr(ir);
        for (const auto& entry : ir.at("commands").items()) {
            const auto matches = [&](const auto& button) { return entry.key() == button.command; };
            if (std::none_of(std::begin(puck::playerButtons), std::end(puck::playerButtons), matches))
                throw std::runtime_error("Unknown Roku navigation key: " + entry.key());
        }
    }
}

static Config readWheelSettings(const Json& doc, Json* saved = nullptr) {
    validateRemoteSettings(doc);
    const auto version = bounded(doc, "version", 1, 4);
    Config c;
    c.policy = displayOptions(doc);
    const Json empty = Json::object();
    const auto& display = version == 4 && !doc.contains("display") ? empty : doc.at("display");
    if (!display.empty() || version < 4) {
        c.policy.darkAfter = 1000ULL * bounded(display, "dark_after_seconds", 1, 3600);
        c.policy.sleepAfter = 60000ULL * bounded(display, "deep_sleep_after_minutes", 1, 1440);
        if (c.policy.sleepAfter < c.policy.darkAfter)
            throw std::runtime_error("Deep sleep precedes screen timeout.");
    }
    const auto& demo = version == 4 && !doc.contains("demo") ? empty : doc.at("demo");
    if (!demo.is_object())
        throw std::runtime_error("Expected an object at demo.");
    if (version >= 3 &&
        (display.contains("scene_buttons") || demo.contains("targets") || demo.contains("inputs")))
        throw std::runtime_error("Use scenes for both tile order and targets.");
    readWorker(c, doc);
    c.volume = volumeRange(demo);
    if (doc.contains("volume_ceiling_db") && !doc.at("volume_ceiling_db").is_null()) {
        const auto& value = doc.at("volume_ceiling_db");
        if (!value.is_number())
            throw std::runtime_error("Expected a number or null at volume_ceiling_db.");
        const double db = value.get<double>();
        if (db <= -80 || db > 0 || std::round(db * 2) != db * 2)
            throw std::runtime_error("Expected -79.5 to 0 in 0.5 dB steps at volume_ceiling_db.");
        c.volumeCeilingDb = db;
    }
    // A standalone switch example has a closed list of fields. A full local
    // settings file can also hold unrelated sections owned by other clients.
    const bool standalone = version == 4 && !doc.contains("display") && !doc.contains("demo");
    auto plan = standalone ? doc : sceneDocument(doc, version);
    auto checks = version == 4 ? expandSceneProperties(plan) : std::vector<SceneChecks>{};
    c.setPlan(switch_plan::resolve(plan));
    for (size_t i = 0; i < checks.size(); ++i) {
        c.targets[i + 1].equipment.tvInput = std::move(checks[i].tvInput);
        c.targets[i + 1].codecRule = std::move(checks[i].codec);
    }
    if (doc.contains("pages"))
        c.pages = page_config::read(doc.at("pages"), sceneIds(plan.at("scenes")));
    readLegacyButtons(c, doc, display);
    const auto checkTarget = [&](const page_config::HomeButton& binding, const std::string& path) {
        const auto* button = std::get_if<equipment_button::Button>(&binding);
        if (!button)
            return;
        const auto* scene = std::get_if<equipment_button::LightingScene>(&button->command);
        if (scene && !c.lighting.count(scene->target))
            throw std::runtime_error("Unknown lighting scene at " + path + ".target");
        const auto* item = std::get_if<equipment_button::Accessory>(&button->command);
        if (item && std::none_of(c.switches.begin(), c.switches.end(),
                                 [&](const auto& role) { return !role.guarded && role.id == item->target; }))
            throw std::runtime_error("Unknown or protected switch at " + path + ".target");
    };
    for (size_t i = 0; i < c.pages.buttons.size(); ++i)
        checkTarget(c.pages.buttons[i], std::string("pages.home.") + page_config::homeSlots[i]);
    for (const auto& [slot, binding] : c.pages.favorites)
        checkTarget(binding, std::string("pages.favorites.") + page_config::homeSlots[slot]);
    for (const auto& [id, changes] : c.pages.byScene)
        for (const auto& [slot, binding] : changes.ring)
            checkTarget(binding, "pages.home.by_scene." + id + "." + page_config::homeSlots[slot]);
    for (size_t i = 0; i < c.pages.shortcuts.size(); ++i)
        checkTarget(c.pages.shortcuts[i].bind, "pages.shortcuts[" + std::to_string(i) + "].bind");
    const auto& scenes = plan.at("scenes");
    for (size_t i = 0; i < scenes.size(); ++i)
        readTarget(c.targets[i + 1], scenes[i], "scenes[" + std::to_string(i) + "].");
    c.initial = version == 4 && !demo.contains("initial_scene")
                    ? 1
                    : c.sceneIndex(demo.at("initial_scene").get<std::string>());
    // Keep references and omit private sections when saving the validated plan.
    if (saved)
        *saved = sceneDocument(doc, version);
    return c;
}

page_config::SceneIds sceneIds(const Json& scenes) {
    page_config::SceneIds ids(scenes.size());
    std::transform(scenes.begin(), scenes.end(), ids.begin(),
                   [](const Json& scene) { return scene.at("id").get<std::string>(); });
    return ids;
}

Config parseWheel(const Json& doc) {
    return readWheelSettings(doc);
}

Json displaySettings(const Settings& settings) {
    return {{"dark_after_seconds", settings.darkAfter / 1000},
            {"deep_sleep_after_minutes", settings.sleepAfter / 60000},
            {"elapsed_time", settings.elapsed},
            {"volume_ring", settings.volumeRing},
            {"show_audio", settings.showAudio},
            {"show_video", settings.showVideo},
            {"remote_min_button_px", settings.remoteMinButtonPx}};
}

// Encode all free text once, including the editor's own name. The dial
// needs only the ordered lists of validated group IDs to finish the object.
std::string draftPrefix(const SceneSet& room, size_t index, Json scene) {
    SceneDraft draft;
    if (!draft.choose(room, index))
        return {};
    scene["id"] = draft.id();
    scene["label"] = draft.label();
    scene.erase("before");
    scene.erase("after_route");
    auto prefix = scene.dump(-1, ' ', true); // ASCII for the serial link.
    prefix.pop_back();                       // SceneDraft::json supplies the closing brace.
    return prefix;
}

// Only the switch compiler's validated fields and the explicit wheel
// settings below may enter a backup. Private connection sections stay local.
Json sceneSettings(const Json& doc, DraftPrefixes* drafts) {
    Json settings;
    const auto cfg = readWheelSettings(doc, &settings);
    for (const auto* key : {"remotes", "roku_ir"})
        if (doc.contains(key))
            settings[key] = doc.at(key);
    settings["display"] = displaySettings(cfg.policy);
    settings["display"]["theme"] = page_config::writeTheme(cfg.policy.theme);
    settings["pages"] = page_config::write(cfg.pages);
    settings["scene_worker"] = {{"timeout_ms", cfg.timing.timeout}, {"max_attempts", cfg.timing.maxAttempts}};
    settings["volume_ceiling_db"] = cfg.volumeCeilingDb ? Json(*cfg.volumeCeilingDb) : Json(nullptr);
    settings["demo"]["initial_scene"] = cfg.targets[cfg.initial].id;
    settings["demo"]["volume"] = {{"min_db", cfg.volume.minDb}, {"max_db", cfg.volume.maxDb}};
    if (drafts)
        drafts->assign(cfg.targets.size(), {});
    for (size_t i = 1; i < cfg.targets.size(); ++i) {
        const auto& target = cfg.targets[i];
        auto& item = settings["scenes"][i - 1];
        item["playback"] = players[static_cast<size_t>(target.playback)];
        if (item.contains("input"))
            item["input"] = target.equipment.input;
        if (item.contains("audio") && item.at("audio").empty())
            item.erase("audio");
        if (drafts)
            drafts->at(i) = draftPrefix(cfg, i, item);
    }
    return settings;
}

Json shareableSettings(const Json& doc) {
    auto settings = sceneSettings(doc);
    // A different room needs its own confirmed Denon limit.
    settings["volume_ceiling_db"] = nullptr;
    // Arrow keys follow the current player automatically. Qualify the emitter in each room.
    settings.erase("roku_ir");
    // Private captures stay in local settings and recovery copies.
    auto& home = settings["pages"]["home"];
    for (const auto& path : ir_button::privateSignals(home))
        home[path] = "none";
    std::map<std::string, std::string> aliases;
    for (auto& item : settings["scenes"]) {
        if (!item.contains("input"))
            continue;
        auto& input = item["input"].get_ref<std::string&>();
        if (denon::inputFromName(input))
            continue;
        auto& alias = aliases[input];
        if (alias.empty())
            alias = "Custom input " + std::to_string(aliases.size());
        input = alias;
    }
    return settings;
}

Json replaceScenes(Json local, const Json& settings) {
    // Replace dictionaries as a unit. A merge alone would keep removed switches.
    for (const auto key : planSections)
        local.erase(key);
    local.erase("subwoofers");
    local.erase("remotes");
    local.erase("roku_ir");
    local.merge_patch(
        {{"pages", nullptr},
         {"display", {{"player_buttons", nullptr}, {"scene_buttons", nullptr}, {"theme", nullptr}}},
         {"demo", {{"volume", nullptr}, {"inputs", nullptr}, {"targets", nullptr}}}});
    // Preserve explicit nulls such as the disabled live volume ceiling.
    local.update(sceneSettings(settings), true);
    return local;
}
} // namespace sim
