#pragma once
#include <string_view>

namespace image_remote {
constexpr bool validId(std::string_view id) {
    return !id.empty() && id.size() <= 64 &&
           id.find_first_not_of("abcdefghijklmnopqrstuvwxyz0123456789_-") == std::string_view::npos;
}
} // namespace image_remote
