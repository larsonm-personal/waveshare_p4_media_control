#pragma once
#include "dashboard.h"
#include <lvgl.h>

namespace sim {
constexpr int width = 964, height = 632, cx = 302, cy = 297, rim = 267;
enum class Tool { none, quieter, louder, motion, power, dark, advance, remote, loss, link, standby, plugTest, retry, input, sound, compression, dynamicVolume };
Tool toolAt(int x, int y, bool dialDemo = false);
bool onRim(int x, int y);
void drawPanel(lv_layer_t* layer, const Dashboard& d, int rotation, Tool hover);

// Accumulate partial detents, even when dragging past the angle discontinuity.
struct Drag {
    double last = 0, remainder = 0;
    void begin(int x, int y);
    int move(int x, int y);
};
} // namespace sim
