#pragma once
#include <image_remote.h>
#include <lvgl.h>
#include <memory>
#include <string_view>

namespace remote_store {
// Only the storage owner changes banks. Every selection revokes the
// previous tickets, even if a public revision or bank number is reused.
struct Identity {
    std::string role;
    uint32_t epoch{};
    std::string digest;
    bool current() const;
};
struct Selection {
    image_remote::Profile profile;
    Identity source;
};
using Artwork = std::unique_ptr<lv_svg_node_t, decltype(&lv_svg_node_delete)>;

void useBank(int bank);
Selection loadProfile(std::string_view role);
// Open and destroy artwork under the display lock.
Artwork artwork(const Identity& source);
nlohmann::json measure(std::string_view role);
} // namespace remote_store
