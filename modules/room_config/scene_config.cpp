#include "scene_config.h"
#include <private_ir.h>
#include "scene_properties.h"
#include <switch_config.h>
#include "page_config.h"
#include "theme_config.h"
#include <ui/radial.h>
#include <algorithm>
#include <puck_documents.hpp>
#include <map>
#include <stdexcept>
#include <utility>
#include <nlohmann/json.hpp>

namespace sim {
namespace {
#include <puck_goals.inc>

// The projection fixes goal order, initial selection and which protocol
// values to convert. The receiver library owns input aliases and codecs.
void applyTarget(SceneTarget& target, const Json& t, const PkSceneGoal& goal, size_t index) {
    auto& equipment = target.equipment;
    equipment.receiver = static_cast<av::Goal>(goal.receiver);
    equipment.tv = static_cast<av::Goal>(goal.tv);
    target.playback = static_cast<Scene>(goal.player);
    if (t.contains("input")) {
        const auto& raw = t.at("input").get_ref<const std::string&>();
        const auto input = denon::inputFromName(raw);
        equipment.input = input ? denon::name(*input) : raw;
    }
    for (size_t i = 0; i < std::size(audioOptions); ++i) {
        if (!(goal.options & (1u << i)))
            continue;
        const auto& option = audioOptions[i];
        const auto& raw = t.at("audio").at(option.key).get_ref<const std::string&>();
        const auto parsed = denon::parseSetting(option.key, raw);
        if (!parsed)
            throw std::runtime_error("Invalid scenes[" + std::to_string(index) + "].audio." + option.key);
        target.audio.push_back({option.label, *parsed});
    }
}

// Preserve the generated list of public references. Only the worker
// needs to expand these into ordered switch actions.
Json sceneDocument(const Json& doc) {
    if (doc.contains("subwoofers"))
        throw std::runtime_error("Version 4 uses named switches.");
    Json result{{"version", doc.at("version")}, {"scenes", doc.at("scenes")}};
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
    return doc.contains("display") ? page_config::readDisplay(doc.at("display"), false) : Settings{};
}

static void readLimits(Config& c, const Json& doc, const Json& demo) {
    // The demo player and equipment accounts can coexist in local tool
    // input. Lend only public timing and level facts to the controller.
    Json limits{{"version", doc.at("version")}};
    if (demo.contains("volume"))
        limits["demo"]["volume"] = demo.at("volume");
    for (const char* key : {"scene_worker", "volume_ceiling_db"})
        if (doc.contains(key))
            limits[key] = doc.at(key);
    puck::abi::Documents().check(limits.dump(), PK_SECTION_LIMITS, false);
    if (limits.contains("scene_worker")) {
        const auto& worker = limits.at("scene_worker");
        c.timing.maxAttempts = worker.value("max_attempts", c.timing.maxAttempts);
        c.timing.timeout = worker.value("timeout_ms", c.timing.timeout);
    }
    if (demo.contains("volume")) {
        const auto& range = demo.at("volume");
        c.volume.minDb = range.value("min_db", c.volume.minDb);
        c.volume.maxDb = range.value("max_db", c.volume.maxDb);
    }
    if (limits.contains("volume_ceiling_db") && !limits.at("volume_ceiling_db").is_null())
        c.volumeCeilingDb = limits.at("volume_ceiling_db").get<double>();
}

static Config readWheelSettings(const Json& doc, Json* saved = nullptr) {
    validateRemoteSettings(doc);
    Config c;
    const Json empty = Json::object();
    const auto& display = !doc.contains("display") ? empty : doc.at("display");
    c.policy = page_config::readDisplay(display, true);
    const auto& demo = !doc.contains("demo") ? empty : doc.at("demo");
    if (!demo.is_object())
        throw std::runtime_error("Expected an object at demo.");
    if (demo.contains("targets") || demo.contains("inputs"))
        throw std::runtime_error("Use scenes for both tile order and targets.");
    readLimits(c, doc, demo);
    // A standalone switch example has a closed list of fields. A full local
    // settings file can also hold unrelated sections owned by other clients.
    const bool standalone = !doc.contains("display") && !doc.contains("demo");
    auto plan = standalone ? doc : sceneDocument(doc);
    auto checks = expandSceneProperties(plan);
    c.setPlan(switch_plan::resolve(plan));
    for (size_t i = 0; i < checks.size(); ++i) {
        c.targets[i + 1].equipment.tvInput = std::move(checks[i].tvInput);
        c.targets[i + 1].codecRule = std::move(checks[i].codec);
    }
    if (doc.contains("pages"))
        c.pages = page_config::read(doc.at("pages"), sceneIds(plan.at("scenes")));
    Json request{{"scenes", plan.at("scenes")}};
    if (demo.contains("initial_scene"))
        request["initial"] = demo.at("initial_scene");
    for (const auto& role : c.switches)
        request["outlets"].push_back({role.id, role.guarded});
    for (const auto& [id, unused] : c.lighting)
        request["lighting"].push_back(id);
    auto reference = [&](const page_config::HomeButton& binding, const std::string& path) {
        const auto* button = std::get_if<equipment_button::Button>(&binding);
        if (!button)
            return;
        if (const auto* light = std::get_if<equipment_button::LightingScene>(&button->command))
            request["buttons"].push_back({path, "light", light->target});
        if (const auto* item = std::get_if<equipment_button::Accessory>(&button->command))
            request["buttons"].push_back({path, "switch", item->target});
    };
    for (size_t i = 0; i < c.pages.buttons.size(); ++i)
        reference(c.pages.buttons[i], std::string("pages.home.") + page_config::homeSlots[i]);
    for (const auto& [slot, binding] : c.pages.favorites)
        reference(binding, std::string("pages.favorites.") + page_config::homeSlots[slot]);
    for (const auto& [id, changes] : c.pages.byScene)
        for (const auto& [slot, binding] : changes.ring)
            reference(binding, "pages.home.by_scene." + id + "." + page_config::homeSlots[slot]);
    for (size_t i = 0; i < c.pages.shortcuts.size(); ++i)
        reference(c.pages.shortcuts[i].bind, "pages.shortcuts[" + std::to_string(i) + "].bind");
    const auto goals = puck::abi::Documents().goals(request);
    for (size_t i = 0; i < goals.size(); ++i) {
        applyTarget(c.targets.at(i + 1), plan.at("scenes").at(i), goals[i], i);
        if (goals[i].initial)
            c.initial = i + 1;
    }
    // Keep references and omit private sections when saving the validated plan.
    if (saved)
        *saved = sceneDocument(doc);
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
    // Review exactly the shareable projection, after removing the private
    // ceiling, room-specific routes, IR captures and emitter selection.
    puck::abi::Documents().check(settings.dump(), PK_SECTION_WHEEL, false);
    return settings;
}

Json replaceScenes(Json local, const Json& settings) {
    // Replace dictionaries as a unit. A merge alone would keep removed switches.
    for (const auto key : planSections)
        local.erase(key);
    local.erase("remotes");
    local.erase("roku_ir");
    local.merge_patch(
        {{"pages", nullptr}, {"display", {{"theme", nullptr}}}, {"demo", {{"volume", nullptr}}}});
    // Preserve explicit nulls such as the disabled live volume ceiling.
    local.update(sceneSettings(settings), true);
    return local;
}
} // namespace sim
