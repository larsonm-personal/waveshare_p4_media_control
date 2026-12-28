#pragma once
#include <nlohmann/json_fwd.hpp>
#include <string>

namespace image_remote {
// The caller verifies the input digest and updates it if fitting or filtering changes the SVG.
bool prepareArtwork(nlohmann::json& document, std::string& svg, const nlohmann::json& hideTags);
} // namespace image_remote
