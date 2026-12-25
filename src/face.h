#pragma once
#include "puck.h"
#include <lvgl.h>

namespace puck {
// Origin is the top left of the 466 x 466 panel, independent of the simulator.
void drawFace(lv_layer_t* layer, int x, int y, const Face& face);
}
