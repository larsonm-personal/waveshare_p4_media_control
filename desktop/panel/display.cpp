#include "display.h"
#include <chrono>

namespace sim {
namespace {
lv_display_t* createDisplay(uint32_t* pixels) {
    lv_init();
    lv_tick_set_cb([]() -> uint32_t {
        using namespace std::chrono;
        return static_cast<uint32_t>(
            duration_cast<milliseconds>(steady_clock::now().time_since_epoch()).count());
    });
    auto* display = lv_display_create(width, height);
    lv_display_set_color_format(display, LV_COLOR_FORMAT_XRGB8888);
    lv_display_set_buffers(display, pixels, nullptr, width * height * 4, LV_DISPLAY_RENDER_MODE_FULL);
    lv_display_set_flush_cb(display,
                            [](lv_display_t* d, const lv_area_t*, uint8_t*) { lv_display_flush_ready(d); });
    auto* screen = lv_display_get_screen_active(display);
    lv_obj_remove_flag(screen, LV_OBJ_FLAG_SCROLLABLE);
    return display;
}
} // namespace

Display::Display()
    : pixels(width * height), display(createDisplay(pixels.data())), mouse(lv_indev_create()),
      face(lv_display_get_screen_active(display), cx - puck::ui::radius, cy - puck::ui::radius,
           [this](puck::Key key) {
               if (pressed.key == key && (key == puck::Key::scrollUp || key == puck::Key::scrollDown))
                   ++pressed.count;
               pressed.key = key;
           }),
      buttons(lv_display_get_screen_active(display), pressed.tool) {
    lv_indev_set_display(mouse, display);
    lv_indev_set_type(mouse, LV_INDEV_TYPE_POINTER);
    lv_indev_set_mode(mouse, LV_INDEV_MODE_EVENT);
    lv_indev_set_user_data(mouse, this);
    lv_indev_set_read_cb(mouse, [](lv_indev_t* input, lv_indev_data_t* data) {
        const auto& self = *static_cast<Display*>(lv_indev_get_user_data(input));
        data->point = self.point;
        data->state = self.state;
    });
    auto changed = [](lv_event_t* e) {
        static_cast<Display*>(lv_event_get_user_data(e))->hoverChanged = true;
    };
    lv_indev_add_event_cb(mouse, changed, LV_EVENT_HOVER_OVER, this);
    lv_indev_add_event_cb(mouse, changed, LV_EVENT_HOVER_LEAVE, this);

    lv_obj_add_event_cb(
        lv_display_get_screen_active(display),
        [](lv_event_t* e) {
            const auto& self = *static_cast<Display*>(lv_event_get_user_data(e));
            if (self.dashboard)
                drawPanel(lv_event_get_layer(e), *self.dashboard, self.angle);
        },
        LV_EVENT_DRAW_MAIN, this);
}

Display::~Display() {
    lv_indev_delete(mouse);
    lv_display_delete(display);
}

const uint32_t* Display::render(const Dashboard& d, int rotation) {
    dashboard = &d;
    angle = rotation;
    face.show(d.face);
    buttons.show(d);
    lv_obj_invalidate(lv_display_get_screen_active(display));
    lv_refr_now(display);
    dashboard = nullptr;
    return pixels.data();
}

void Display::pointer(int x, int y, lv_indev_state_t next) {
    point = {x, y};
    state = next;
    lv_indev_read(mouse);
}

Tap Display::touch(int x, int y, bool down) {
    pressed = {};
    pointer(x, y, down ? LV_INDEV_STATE_PRESSED : LV_INDEV_STATE_RELEASED);
    return pressed;
}

void Display::cancelTouch() {
    face.cancelTouch();
    touch(point.x, point.y, false);
}

Tap Display::tap(int x, int y) {
    const auto press = touch(x, y, true);
    const auto release = touch(x, y, false);
    return press.key != puck::Key::none || press.tool != Tool::none ? press : release;
}

bool Display::hover(int x, int y) {
    hoverChanged = false;
    pointer(x, y, LV_INDEV_STATE_RELEASED);
    return hoverChanged;
}
} // namespace sim
