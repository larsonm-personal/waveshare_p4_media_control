#pragma once
#include "dashboard.h"
#include <lvgl.h>
#include <optional>

namespace sim {
constexpr int width = 964, height = 632, cx = 302, cy = 297, rim = 267;
bool onRim(int x, int y);
void drawPanel(lv_layer_t* layer, const Dashboard& d, int rotation);

// Accumulate partial detents, even when dragging past the angle discontinuity.
struct Drag {
    std::optional<double> last;
    double remainder = 0;
    void begin(int x, int y);
    int move(int x, int y);
};
} // namespace sim
