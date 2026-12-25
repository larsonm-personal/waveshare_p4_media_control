#include "display.h"
#include <chrono>

namespace sim {
Display::Display() : pixels(width*height) {
    lv_init();
    lv_tick_set_cb([]() -> uint32_t {
        using namespace std::chrono;
        return static_cast<uint32_t>(duration_cast<milliseconds>(steady_clock::now().time_since_epoch()).count());
    });
    display = lv_display_create(width,height);
    lv_display_set_color_format(display, LV_COLOR_FORMAT_XRGB8888);
    lv_display_set_buffers(display,pixels.data(),nullptr,width*height*4,LV_DISPLAY_RENDER_MODE_FULL);
    lv_display_set_flush_cb(display, [](lv_display_t* d, const lv_area_t*, uint8_t*) {
        lv_display_flush_ready(d);
    });
    lv_obj_add_event_cb(lv_screen_active(), [](lv_event_t* e) {
        const auto& self = *static_cast<Display*>(lv_event_get_user_data(e));
        if (self.dashboard)
            drawPanel(lv_event_get_layer(e), *self.dashboard, self.angle, self.tool);
    },LV_EVENT_DRAW_MAIN,this);
}

const uint32_t* Display::render(const Dashboard& d, int rotation, Tool hover) {
    dashboard = &d;
    angle = rotation;
    tool = hover;
    lv_obj_invalidate(lv_screen_active());
    lv_refr_now(display);
    dashboard = nullptr;
    return pixels.data();
}
} // namespace sim
