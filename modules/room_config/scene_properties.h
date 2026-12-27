#pragma once
#include <scenes/codec_rule.h>
#include <optional>
#include <string>
#include <vector>
#include <nlohmann/json_fwd.hpp>

namespace sim {
// Resolve named goals on a working copy. The saved wheel keeps its references.
// The switch resolver and receiver parsers consume their usual short fields.
// Indexed like the scenes array, before the Off tile.
struct SceneChecks {
    std::string tvInput;
    std::optional<CodecRule> codec;
};
std::vector<SceneChecks> expandSceneProperties(nlohmann::json& plan);
// Map scene properties to controls in the editor.
nlohmann::json sceneFields(const nlohmann::json& plan);
} // namespace sim
