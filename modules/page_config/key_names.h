#pragma once
#include <puck_abi.h>
#include <iterator>
#include <string_view>

namespace page_config::keyboard {
// Keyboard/Keypad usage IDs, in order from 0x04 through 0x65. The JSON
// names refer to physical keys, independent of the active text layout.
#include <puck_keyboard.inc>
inline constexpr unsigned first = 4;
static_assert(first + std::size(names) == 102);
} // namespace page_config::keyboard
