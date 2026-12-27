#include "surface.h"
#include <cstdlib>
#include <utility>

namespace dial_test {
using namespace puck;
namespace {
lv_display_t* makeDisplay(uint16_t* buffer) {
    lv_init();
    auto* display = lv_display_create(Surface::side, Surface::side);
    lv_display_set_color_format(display, LV_COLOR_FORMAT_RGB565);
    lv_display_set_buffers(display, buffer, nullptr, sizeof(Surface::Frame), LV_DISPLAY_RENDER_MODE_FULL);
    lv_display_set_flush_cb(display,
                            [](lv_display_t* d, const lv_area_t*, uint8_t*) { lv_display_flush_ready(d); });
    lv_obj_set_style_bg_color(lv_screen_active(), lv_color_black(), 0);
    return display;
}
} // namespace

Surface::Surface(Frame& frameBuffer, FaceView::OnPress onPress)
    : buffer(frameBuffer), display(makeDisplay(buffer.pixels)), touch(lv_indev_create()),
      view(lv_screen_active(), 0, 0, std::move(onPress)) {
    lv_indev_set_type(touch, LV_INDEV_TYPE_POINTER);
    lv_indev_set_mode(touch, LV_INDEV_MODE_EVENT);
    lv_indev_set_user_data(touch, this);
    lv_indev_set_read_cb(touch, [](lv_indev_t* input, lv_indev_data_t* data) {
        auto& self = *static_cast<Surface*>(lv_indev_get_user_data(input));
        data->point = self.point;
        data->state = self.pressed ? LV_INDEV_STATE_PRESSED : LV_INDEV_STATE_RELEASED;
    });
}

Surface::~Surface() {
    lv_indev_delete(touch);
    lv_display_delete(display);
}

void Surface::show(const Face& face) {
    view.show(face);
    lv_refr_now(display);
    ++frame;
}

void Surface::pointer(int x, int y, bool down) {
    point = {x, y};
    pressed = down;
    lv_indev_read(touch);
}

void Surface::touchCommand(const char* line) {
    const char code = *line;
    if (code == 'c') {
        view.cancelTouch();
        pointer(point.x, point.y, false);
        return;
    }
    if (code != 'd' && code != 'u' && code != 't')
        return;
    char *afterX, *afterY;
    const long x = std::strtol(line + 1, &afterX, 10);
    const long y = std::strtol(afterX, &afterY, 10);
    if (afterY == afterX)
        return;
    if (code != 'u')
        pointer(int(x), int(y), true);
    if (code != 'd')
        pointer(int(x), int(y), false);
}
} // namespace dial_test
