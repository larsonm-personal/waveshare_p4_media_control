#pragma once
#include <lvgl.h>
#include <face.h>
#include <demo_dial.h>

namespace trial {
class WheelStore;
}
namespace ota_trial {
// LVGL task only. The room uses the console and touch surface after leaving.
void start(lv_display_t* display, sim::DemoDial& dial, trial::WheelStore& storage, puck::FaceView& view,
           void (*rotate)(int));
bool active();
const char* roomInput(puck::Millis now);
bool sharing();
void publish(const puck::Face& face, bool invalidate);
void turn(int steps);
} // namespace ota_trial
