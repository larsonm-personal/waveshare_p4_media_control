#pragma once
#include <lvgl.h>

namespace signed_app {
// Start while the display is locked. All checks run on the LVGL task.
void watchBoot(lv_display_t* display, bool settingsOk);
bool checking();
} // namespace signed_app
