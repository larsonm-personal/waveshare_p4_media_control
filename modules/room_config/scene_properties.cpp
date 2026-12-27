#include "scene_properties.h"
#include <image_remote.h>
#include <algorithm>
#include <map>
#include <stdexcept>
#include <string>
#include <nlohmann/json.hpp>

namespace sim {
namespace {
using Json = nlohmann::json;
using Names = std::map<std::string, std::string>;
constexpr auto tvInput = "tv.input";
constexpr auto input = "receiver.input";
constexpr auto compression = "receiver.compression";

// These pairs are implemented by the existing typed targets. Accept the complete
// pair or reject it, including any extra fields, credentials or device addresses.
std::string binding(const std::string& name, const Json& spec, const Json& switches) {
    if (name.empty() || name.size() > 64 ||
        name.find_first_not_of("abcdefghijklmnopqrstuvwxyz0123456789_.-") != std::string::npos)
        throw std::runtime_error("Invalid name in properties.");
    const auto path = "properties." + name;
    if (!spec.is_object() || spec.size() != 2 || !spec.contains("set") || !spec.contains("read"))
        throw std::runtime_error("Expected set and read at " + path);
    const auto& set = spec.at("set");
    const auto& read = spec.at("read");
    if (set == Json{{"device", "denon"}, {"action", "input"}} &&
        read == Json{{"device", "denon"}, {"field", "main_zone.input"}})
        return input;
    if (set == Json{{"device", "denon"}, {"action", "compression"}} &&
        read == Json{{"device", "denon"}, {"field", "signal.compression"}})
        return compression;
    if (set.contains("target") && set.at("target").is_string()) {
        const auto& role = set.at("target").get_ref<const std::string&>();
        if (switches.contains(role) &&
            set == Json{{"device", "home_assistant"}, {"action", "switch"}, {"target", role}} &&
            read == Json{{"device", "home_assistant"}, {"field", "state"}, {"target", role}})
            return role;
    }
    throw std::runtime_error("Unsupported setter or incompatible readback at " + path);
}

Names propertyNames(const Json& doc) {
    Names names;
    if (!doc.contains("properties"))
        return names;
    const auto& properties = doc.at("properties");
    if (!properties.is_object())
        throw std::runtime_error("Expected an object at properties.");
    const Json empty;
    const auto& switches = doc.contains("switches") ? doc.at("switches") : empty;
    for (const auto& [name, spec] : properties.items()) {
        const auto key = binding(name, spec, switches);
        if ((name == input || name == tvInput || name == compression || switches.contains(name)) &&
            name != key)
            throw std::runtime_error("Cannot redirect built-in property " + name);
        names.emplace(name, key);
    }
    return names;
}

const std::string& resolve(const Names& names, const std::string& name) {
    const auto found = names.find(name);
    return found == names.end() ? name : found->second;
}

void sceneGoals(Json& scene, SceneChecks& checks, const Names& names, const std::string& path) {
    const auto& goals = scene.at("ensure");
    if (!goals.is_object() || goals.empty())
        throw std::runtime_error("Expected a nonempty object at " + path);
    for (const auto& [name, value] : goals.items()) {
        const auto& key = resolve(names, name);
        if (key == input) {
            if (scene.contains("input"))
                throw std::runtime_error("Duplicate input goal at " + path);
            const auto source =
                value.is_string() ? denon::inputFromName(value.get_ref<const std::string&>()) : std::nullopt;
            if (!source)
                throw std::runtime_error("Expected a Denon input at " + path + "." + name);
            scene["input"] = denon::name(*source);
        } else if (key == tvInput) {
            if (!value.is_string() || !image_remote::validTvInputId(value.get_ref<const std::string&>()))
                throw std::runtime_error("Expected a TV input ID at " + path + "." + name);
            if (scene.contains("tv") && scene.at("tv") == "off")
                throw std::runtime_error("Cannot check TV input with TV off at " + path);
            checks.tvInput = value.get<std::string>();
        } else if (key == compression) {
            if (scene.contains("audio") && !scene.at("audio").is_object())
                throw std::runtime_error("Expected an audio object for " + path);
            auto& audio = scene["audio"];
            if (audio.contains("compression"))
                throw std::runtime_error("Duplicate compression goal at " + path);
            audio["compression"] = value;
        } else {
            throw std::runtime_error("Expected a scene property at " + path + "." + name +
                                     ". Use subscenes for switches.");
        }
    }
    scene.erase("ensure");
}

std::optional<denon::Compression> branch(const Json& list, const Names& names, const std::string& path) {
    if (!list.is_array() || list.size() > 1)
        throw std::runtime_error("Expected zero or one compression goal at " + path);
    if (list.empty())
        return {};
    const auto& item = list.front();
    if (item.size() != 2 || !item.contains("ensure") || !item.at("ensure").is_string() ||
        resolve(names, item.at("ensure").get_ref<const std::string&>()) != compression ||
        !item.contains("value") || !item.at("value").is_string())
        throw std::runtime_error("Expected a compression property and value at " + path);
    const auto command = denon::parseSetting("compression", item.at("value").get_ref<const std::string&>());
    if (!command)
        throw std::runtime_error("Invalid compression at " + path);
    return std::get<denon::Compression>(*command);
}

CodecRule codecRule(const Json& scene, const Names& names, const std::string& path) {
    if (!scene.contains("receiver") || scene.at("receiver") != "on")
        throw std::runtime_error("A codec rule needs receiver on at " + path);
    if (scene.contains("audio") && scene.at("audio").contains("compression"))
        throw std::runtime_error("Duplicate compression goal at " + path);

    const auto& rules = scene.at("rules");
    if (!rules.is_array() || rules.size() != 1)
        throw std::runtime_error("Expected exactly one rule at " + path);
    const auto& rule = rules.front();
    if (rule.size() != 5 || !rule.contains("when") || rule.at("when") != "after_route" ||
        !rule.contains("if") || !rule.contains("then") || !rule.contains("else") || !rule.contains("unknown"))
        throw std::runtime_error("Expected after_route with if, then, else and unknown at " + path);
    const auto& test = rule.at("if");
    if (test.size() != 3 || !test.contains("device") || test.at("device") != "denon" ||
        !test.contains("field") || test.at("field") != "signal.codec" || !test.contains("equals") ||
        !test.at("equals").is_string())
        throw std::runtime_error("Expected Denon signal.codec equality at " + path + ".if");
    const auto& codec = test.at("equals").get_ref<const std::string&>();
    if (codec.empty() || codec.size() > 64 || codec.front() == ' ' || codec.back() == ' ' ||
        std::any_of(codec.begin(), codec.end(), [](unsigned char c) { return c < 32 || c > 126; }))
        throw std::runtime_error("Expected a codec name at " + path + ".if.equals");
    const auto& unknown = rule.at("unknown");
    if (unknown != "skip" && unknown != "fail")
        throw std::runtime_error("Expected skip or fail at " + path + ".unknown");
    const auto yes = branch(rule.at("then"), names, path + ".then");
    const auto no = branch(rule.at("else"), names, path + ".else");
    if (!yes && !no)
        throw std::runtime_error("Expected a compression goal in at least one branch at " + path);
    return {codec, yes, no, unknown == "skip" ? UnknownCodec::skip : UnknownCodec::fail};
}
} // namespace

Json sceneFields(const Json& plan) {
    Json fields{{input, "input"}, {compression, "compression"}, {tvInput, "tvInput"}};
    for (const auto& [name, key] : propertyNames(plan)) {
        if (key == input || key == compression)
            fields[name] = fields.at(key);
    }
    return fields;
}

std::vector<SceneChecks> expandSceneProperties(Json& plan) {
    std::vector<SceneChecks> checks;
    const auto names = propertyNames(plan);
    plan.erase("properties");
    if (!names.empty() && plan.contains("subscenes")) {
        // Resolve to physical roles before conflict, delay and power guard checks.
        for (auto& [id, group] : plan.at("subscenes").items()) {
            if (!group.contains("set") || !group.at("set").is_object())
                continue;
            Json goals = Json::object();
            for (const auto& [name, value] : group.at("set").items()) {
                const auto& role = resolve(names, name);
                if (goals.contains(role))
                    throw std::runtime_error("Duplicate switch goal for " + role + " in subscenes." + id);
                goals[role] = value;
            }
            group["set"] = std::move(goals);
        }
    }
    if (plan.contains("scenes") && plan.at("scenes").is_array()) {
        auto& scenes = plan.at("scenes");
        checks.resize(scenes.size());
        for (size_t i = 0; i < scenes.size(); ++i) {
            auto& scene = scenes[i];
            const auto path = "scenes[" + std::to_string(i) + "].";
            if (scene.contains("ensure"))
                sceneGoals(scene, checks[i], names, path + "ensure");
            if (scene.contains("rules")) {
                checks[i].codec = codecRule(scene, names, path + "rules[0]");
                scene.erase("rules");
            }
        }
    }
    return checks;
}
} // namespace sim
