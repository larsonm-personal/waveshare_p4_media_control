#pragma once
#include <scenes/codec_rule.h>
#include <map>
#include <nlohmann/json_fwd.hpp>

namespace sim {
// Resolve named goals on a working copy. The saved wheel keeps its references.
// The switch resolver and receiver parsers consume their usual short fields.
// Rule keys are zero-based indices in the scenes array, before the Off tile.
using CodecRules = std::map<std::size_t, CodecRule>;
CodecRules expandSceneProperties(nlohmann::json& plan);
// Map each supported receiver property to its control in the scene editor.
nlohmann::json receiverFields(const nlohmann::json& plan);
} // namespace sim
