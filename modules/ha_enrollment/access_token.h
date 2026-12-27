#pragma once
#include <algorithm>
#include <array>
#include <string_view>

namespace ha_enrollment {
inline constexpr std::size_t maxTokenBytes = 1024;
using TokenBuffer = std::array<char, maxTokenBytes + 1>;

// Validate the payload after handling an entry prefix or opening an origin-bound record.
// The Windows environment supplies wide characters. The firmware receives UTF-8 bytes.
template <typename Char> constexpr bool validToken(std::basic_string_view<Char> value) {
    if (value.empty() || value.size() > maxTokenBytes)
        return false;
    return std::all_of(value.begin(), value.end(), [](Char c) {
        return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_' ||
               c == '.' || c == '~' || c == '-';
    });
}
} // namespace ha_enrollment
