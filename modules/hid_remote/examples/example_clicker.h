#pragma once
#include <cstdint>

// Synthetic peer used by the offline demos. Its layout differs from the puck.
namespace example_clicker {
inline constexpr std::uint8_t id = 7;
inline constexpr std::uint8_t volume = 1, next = 2, playPause = 4, previous = 8;
inline constexpr std::uint8_t descriptor[] = {
    0x05, 0x0c, 0x09, 1,    0xa1, 1, // Consumer Control
    0x85, id,   0x15, 0,    0x25, 1,    0x09, 0xe9, 0x09, 0xb5, 0x09, 0xcd, 0x09, 0xb6, 0x75,
    1,    0x95, 4,    0x81, 2,                   // four buttons
    0x75, 4,    0x95, 1,    0x81, 3,    0xc0,    // padding
    0x05, 1,    0x09, 6,    0xa1, 1,    0x85, 2, // unrelated keyboard, report 2
    0x05, 7,    0x19, 0,    0x29, 0x65, 0x25, 0x65, 0x75, 8,    0x95, 1,    0x81, 0,    0xc0};
} // namespace example_clicker
