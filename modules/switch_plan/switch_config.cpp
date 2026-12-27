#include "switch_config.h"
#include "switch_phase.h"
#include <algorithm>
#include <set>
#include <stdexcept>
#include <utility>
#include <nlohmann/json.hpp>

namespace switch_plan {
namespace {
using Json = nlohmann::json;
using std::string;

void require(bool condition, const string& message) {
    if (!condition)
        throw std::runtime_error(message);
}

} // namespace

// Reject duplicate keys before the JSON object can silently keep the last value.
Json readDocument(std::istream& input, bool jsonc) {
    std::vector<std::set<string>> keys;
    using Event = Json::parse_event_t;
    return Json::parse(
        input,
        [&](int depth, Event event, Json& value) {
            if (jsonc && depth > 16)
                throw std::runtime_error("Settings nested too deeply.");
            if (event == Event::object_start)
                keys.emplace_back();
            if (event == Event::key)
                require(keys.back().insert(value.get<string>()).second,
                        "Duplicate JSON key in switch configuration.");
            if (event == Event::object_end)
                keys.pop_back();
            return true;
        },
        true, jsonc);
}

namespace {
void fields(const Json& obj, const string& path, std::initializer_list<const char*> allowed) {
    require(obj.is_object(), "Expected an object at " + path);
    for (const auto& [key, value] : obj.items())
        require(std::find(allowed.begin(), allowed.end(), key) != allowed.end(),
                "Unknown field in " + path + "." + key);
}

const Json& section(const Json& obj, const char* key) {
    static const auto empty = Json::object();
    if (!obj.contains(key))
        return empty;
    const auto& value = obj.at(key);
    require(value.is_object(), string("Expected an object at ") + key);
    return value;
}

string id(const Json& value, const string& path) {
    require(value.is_string(), "Expected an ID at " + path);
    const auto& text = value.get_ref<const string&>();
    require(!text.empty() && text.size() <= 64 && text.front() != '-' &&
                text.find_first_not_of("abcdefghijklmnopqrstuvwxyz0123456789_-") == string::npos,
            "Invalid ID at " + path);
    return text;
}

string label(const Json& obj, const string& path) {
    const auto text = obj.value("label", string{});
    require(text.size() <= 64 && text.find_first_not_of(' ') != string::npos &&
                std::none_of(text.begin(), text.end(), [](unsigned char c) { return c < 32 || c == 127; }),
            "Invalid label at " + path);
    return text;
}

unsigned delay(const Json& obj, const char* key, const string& path) {
    const auto& ms = obj.at(key);
    require(ms.is_number_integer() && ms >= 0 && ms.get<Json::number_unsigned_t>() <= 60000,
            "Expected 0 to 60000 ms at " + path + "." + key);
    return ms.get<unsigned>();
}

struct Resolver {
    Plan plan;

    void readSwitches(const Json& switches) {
        for (const auto& [key, item] : switches.items()) {
            const auto path = "switches." + key;
            fields(item, path, {"label", "via", "feedback"});
            require(item.value("via", "") == "home_assistant", "Expected home_assistant at " + path + ".via");
            require(item.value("feedback", "state") == "state", "Expected state at " + path + ".feedback");
            plan.switches.push_back({id(key, "switches"), label(item, path)});
        }
    }

    void readGroups(const Json& definitions) {
        for (const auto& [key, item] : definitions.items()) {
            const auto path = "subscenes." + key;
            fields(item, path, {"label", "set", "required", "receiver_on_ms"});
            const auto& values = section(item, "set");
            require(!values.empty(), "Missing or empty set at " + path);
            require(!item.contains("required") || item.at("required").is_boolean(),
                    "Expected true or false at " + path + ".required");
            const bool required = item.value("required", true);
            const unsigned wait = item.contains("receiver_on_ms") ? delay(item, "receiver_on_ms", path) : 0;
            Targets targets;
            for (const auto& [name, state] : values.items()) {
                const auto& slots = plan.switches;
                const auto slot =
                    std::find_if(slots.begin(), slots.end(), [&](const Switch& s) { return s.id == name; });
                require(slot != slots.end(), "Unknown switch " + name + " in " + path);
                require(state == "on" || state == "off", "Expected on or off at " + path + ".set." + name);
                const bool on = state == "on";
                targets.push_back(
                    {std::size_t(slot - slots.begin()), on, required, on ? wait : 0, plan.groups.size()});
            }
            require(!wait ||
                        std::any_of(targets.begin(), targets.end(), [](const Target& t) { return t.on; }),
                    "receiver_on_ms needs an on target in " + path);
            plan.groups.push_back({id(key, "subscenes"), label(item, path), std::move(targets)});
        }
    }

    std::size_t lookup(const Json& ref, const string& path) const {
        const auto key = id(ref, path);
        const auto& groups = plan.groups;
        const auto found =
            std::find_if(groups.begin(), groups.end(), [&](const Group& g) { return g.id == key; });
        require(found != groups.end(), "Unknown sub-scene " + key + " in " + path);
        return std::size_t(found - groups.begin());
    }

    void readGuard(const Json& guard) {
        const string path = "receiver_guard";
        fields(guard, path, {"before_power_change", "off_lead_ms"});
        require(guard.contains("before_power_change") && guard.contains("off_lead_ms"), "Incomplete " + path);
        plan.beforePowerChange = plan.groups[lookup(guard.at("before_power_change"), path)].targets;
        for (const auto& target : plan.beforePowerChange)
            require(target.required && !target.on, "receiver_guard needs required off targets.");
        plan.offLeadMs = delay(guard, "off_lead_ms", path);
    }

    GroupList references(const Json& scene, const char* field, const string& path) const {
        GroupList result;
        if (!scene.contains(field))
            return result;
        const auto& refs = scene.at(field);
        const auto where = path + "." + field;
        require(refs.is_array(), "Expected a list at " + where);
        for (const auto& ref : refs) {
            const auto index = lookup(ref, where);
            if (std::find(result.begin(), result.end(), index) == result.end())
                result.push_back(index);
        }
        return result;
    }

    Targets expand(const GroupList& refs, bool before, const string& path) const {
        auto phase = expandPhase(plan.groups, refs, plan.beforePowerChange, before);
        switch (phase.error) {
        case PhaseError::none:
            return std::move(phase.targets);
        case PhaseError::conflict:
            throw std::runtime_error("Conflicting states for " + plan.switches[phase.slot].id + " in " +
                                     path);
        case PhaseError::delayed:
            throw std::runtime_error("receiver_on_ms requires after_route in " + path);
        case PhaseError::guarded:
            throw std::runtime_error("Guarded switch " + plan.switches[phase.slot].id +
                                     " cannot turn on in " + path);
        }
        throw std::logic_error("Unknown switch phase error");
    }

    Phases phases(const Json& scene, const string& path, const string& receiver,
                  GroupRefs* keep = nullptr) const {
        GroupRefs groups{references(scene, "before", path), references(scene, "after_route", path)};
        Phases result{expand(groups.before, true, path + ".before"),
                      expand(groups.afterRoute, false, path + ".after_route")};
        if (keep)
            *keep = std::move(groups);
        for (const auto& task : result.afterRoute)
            require(!task.receiverOnMs || receiver == "on", "receiver_on_ms requires receiver on in " + path);

        // Check the actual slots. A renamed or overlapping group must obey the same guard.
        for (const auto& guard : plan.beforePowerChange) {
            const auto& name = plan.switches[guard.slot].id;
            bool confirmedOff = false;
            for (const auto& task : result.before) {
                if (task.slot != guard.slot)
                    continue;
                confirmedOff = task.required;
            }
            // Also covers starting All off with a receiver already in standby.
            require(receiver != "off" || confirmedOff,
                    "Missing required off for " + name + " in " + path + ".before");
            for (const auto& task : result.afterRoute)
                require(task.slot != guard.slot || !task.on || receiver == "on",
                        "Guarded switch " + name + " requires receiver on in " + path);
        }
        return result;
    }

    void readScenes(const Json& doc) {
        const auto& defaults = section(doc, "new_scene_defaults");
        fields(defaults, "new_scene_defaults", {"before", "after_route"});
        plan.newSceneDefaults = phases(defaults, "new_scene_defaults", "on", &plan.newSceneGroups);
        const auto& off = section(doc, "all_off");
        fields(off, "all_off", {"before", "after_route"});
        plan.scenes.push_back({"off", "All off", phases(off, "all_off", "off")});

        std::set<string> ids{"off"};
        require(doc.contains("scenes"), "Missing scenes.");
        const auto& scenes = doc.at("scenes");
        require(scenes.is_array() && !scenes.empty() && scenes.size() <= 4, "Expected one to four scenes.");
        for (const auto& scene : scenes) {
            const auto key = id(scene.at("id"), "scenes");
            const auto path = "scenes." + key;
            require(ids.insert(key).second, "Duplicate or reserved scene ID " + key);
            fields(scene, path,
                   {"id", "label", "receiver", "tv", "input", "audio", "playback", "before", "after_route"});
            const auto receiver = scene.value("receiver", "");
            require(receiver == "on" || receiver == "off" || receiver == "leave",
                    "Invalid receiver at " + path);
            plan.scenes.push_back({key, label(scene, path), phases(scene, path, receiver)});
        }
    }
};
} // namespace

Plan read(std::istream& input) {
    return resolve(readDocument(input));
}

Plan resolve(const Json& doc) {
    require(doc.is_object() && doc.contains("version") && doc.at("version").is_number_integer() &&
                doc.at("version") == 4,
            "Expected version 4 for switch preview.");
    // A misspelled optional section such as receiver_guard must not silently vanish.
    fields(doc, "wheel",
           {"version", "switches", "lighting_scenes", "subscenes", "receiver_guard", "new_scene_defaults",
            "all_off", "scenes", "scene_worker", "volume_ceiling_db", "remotes", "display", "pages", "demo",
            "denon", "home_assistant"});
    Resolver r;
    const auto& switches = section(doc, "switches");
    r.readSwitches(switches);
    const auto& lighting = section(doc, "lighting_scenes");
    for (const auto& [key, item] : lighting.items()) {
        const auto path = "lighting_scenes." + key;
        fields(item, path, {"label"});
        require(!switches.contains(key), "Role also used by a switch at " + path);
        r.plan.lighting.emplace(id(key, path), label(item, path));
    }
    r.readGroups(section(doc, "subscenes"));
    if (doc.contains("receiver_guard"))
        r.readGuard(doc.at("receiver_guard"));
    // Resolve safety by slot, independent of role names, group names and page labels.
    for (const auto& target : r.plan.beforePowerChange)
        r.plan.switches.at(target.slot).guarded = true;
    for (const auto& group : r.plan.groups)
        for (const auto& target : group.targets)
            if (target.receiverOnMs)
                r.plan.switches.at(target.slot).guarded = true;
    r.readScenes(doc);
    return std::move(r.plan);
}
} // namespace switch_plan
