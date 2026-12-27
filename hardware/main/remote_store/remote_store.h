#pragma once
#include <image_remote.h>
#include <lvgl.h>
#include <memory>
#include <string_view>

namespace remote_store {
// The drawing and hit polygons share the SVG viewBox. Use (and release)
// the parsed tree while holding the display lock.
struct Handset {
    image_remote::Profile profile;
    std::unique_ptr<lv_svg_node_t, decltype(&lv_svg_node_delete)> artwork{nullptr, lv_svg_node_delete};
};

// Select once on boot, before opening any layouts.
void useBank(int bank);
image_remote::Profile loadProfile(std::string_view role);
Handset load(std::string_view role);
nlohmann::json measure(std::string_view role);
} // namespace remote_store
