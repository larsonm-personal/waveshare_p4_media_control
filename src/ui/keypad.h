#pragma once
#include <array>
#include "radial.h"

namespace puck::ui {
inline constexpr std::array<const char*, 9> keypadSlots{
    "top_left", "up", "top_right", "left", "center", "right", "bottom_left", "down", "bottom_right"};

struct KeypadRegions {
    std::array<Circle, keypadSlots.size()> circles{{
        {-112, -94, 41},
        {0, -94, 42},
        {112, -94, 41},
        {-112, 0, 45},
        {0, 0, 46},
        {112, 0, 45},
        {-112, 94, 41},
        {0, 94, 42},
        {112, 94, 41},
    }};
    Rectangle done = topBar;
    Rectangle transport = bottomBar;
};
} // namespace puck::ui
