#pragma once
#include <iterator>
#include <string_view>

namespace page_config::keyboard {
// Keyboard/Keypad usage IDs, in order from 0x04 through 0x65. The JSON
// names refer to physical keys, independent of the active text layout.
inline constexpr std::string_view names[] = {
    // 0x04
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "g",
    "h",
    // 0x0c
    "i",
    "j",
    "k",
    "l",
    "m",
    "n",
    "o",
    "p",
    // 0x14
    "q",
    "r",
    "s",
    "t",
    "u",
    "v",
    "w",
    "x",
    // 0x1c
    "y",
    "z",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    // 0x24
    "7",
    "8",
    "9",
    "0",
    "enter",
    "escape",
    "backspace",
    "tab",
    // 0x2c
    "space",
    "minus",
    "equal",
    "left_bracket",
    "right_bracket",
    "backslash",
    "non_us_hash",
    "semicolon",
    // 0x34
    "quote",
    "backquote",
    "comma",
    "period",
    "slash",
    "caps_lock",
    "f1",
    "f2",
    // 0x3c
    "f3",
    "f4",
    "f5",
    "f6",
    "f7",
    "f8",
    "f9",
    "f10",
    // 0x44
    "f11",
    "f12",
    "print_screen",
    "scroll_lock",
    "pause",
    "insert",
    "home",
    "page_up",
    // 0x4c
    "delete",
    "end",
    "page_down",
    "right",
    "left",
    "down",
    "up",
    "num_lock",
    // 0x54
    "pad_divide",
    "pad_multiply",
    "pad_minus",
    "pad_plus",
    "pad_enter",
    "pad_1",
    "pad_2",
    "pad_3",
    // 0x5c
    "pad_4",
    "pad_5",
    "pad_6",
    "pad_7",
    "pad_8",
    "pad_9",
    "pad_0",
    "pad_decimal",
    // 0x64
    "non_us_backslash",
    "menu",
};
inline constexpr unsigned first = 4;
static_assert(first + std::size(names) == 102);
} // namespace page_config::keyboard
