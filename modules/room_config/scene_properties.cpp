#include "scene_properties.h"
#include <puck_documents.hpp>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace sim {
using Json = nlohmann::json;
Json sceneFields(const Json& plan) {
    return puck::abi::Documents().properties(plan, true);
}

// The Rust projection resolves aliases, setter/readback pairs, duplicate
// goals and branch selection. Delegate the two protocol conversions to the
// receiver library. Commit to the caller's working copy only.
std::vector<SceneChecks> expandSceneProperties(Json& plan) {
    auto edits = puck::abi::Documents().properties(plan, false);
    plan.erase("properties");
    for (auto& [name, set] : edits.at("sets").items())
        plan.at("subscenes").at(name).at("set") = std::move(set);
    std::vector<SceneChecks> checks(edits.at("checks").size());
    for (auto& change : edits.at("checks")) {
        const auto i = change.at("slot").get<size_t>();
        auto& item = plan.at("scenes").at(i);
        auto& target = checks.at(i);
        if (change.contains("input")) {
            const auto& key = change.at("input").get_ref<const std::string&>();
            const auto value = denon::inputFromName(item.at("ensure").at(key).get_ref<const std::string&>());
            if (!value)
                throw std::runtime_error("Expected a Denon input at scenes[" + std::to_string(i) +
                                         "].ensure." + key);
            item["input"] = denon::name(*value);
        }
        if (change.contains("tv"))
            target.tvInput = change.at("tv").get<std::string>();
        if (change.contains("compression"))
            item["audio"]["compression"] = std::move(change.at("compression"));
        if (change.contains("codec")) {
            auto level = [&](const char* branch) -> std::optional<denon::Compression> {
                if (!change.contains(branch))
                    return {};
                const auto value =
                    denon::parseSetting("compression", change.at(branch).get_ref<const std::string&>());
                if (!value)
                    throw std::runtime_error("Invalid compression at scenes[" + std::to_string(i) +
                                             "].rules[0]." + branch);
                return std::get<denon::Compression>(*value);
            };
            target.codec = CodecRule{change.at("codec").get<std::string>(), level("then"), level("else"),
                                     change.at("skip").get<bool>() ? UnknownCodec::skip : UnknownCodec::fail};
        }
        if (item.is_object()) {
            item.erase("ensure");
            item.erase("rules");
        }
    }
    return checks;
}
} // namespace sim
