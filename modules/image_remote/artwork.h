#pragma once
#include <nlohmann/json_fwd.hpp>
#include <string>

namespace image_remote {
// The caller verifies the input digest and updates it if filtering changes the SVG.
bool prepareArtwork(nlohmann::json& document, std::string& svg, bool hideApps);
} // namespace image_remote
