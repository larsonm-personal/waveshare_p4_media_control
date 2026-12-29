#pragma once
#include <nlohmann/json_fwd.hpp>
#include <string>
#include <vector>

namespace image_remote {
// The caller verifies the input digest and updates it if fitting or filtering changes the SVG.
// One entry per original key, true to remove. The source map and the
// reviewed drawing are fitted together even when all keys are visible.
bool prepareSelected(nlohmann::json& document, std::string& svg, const std::vector<bool>& hidden);
bool prepareArtwork(nlohmann::json& document, std::string& svg, const nlohmann::json& hideTags);
} // namespace image_remote
