#pragma once
#include "face.h"

namespace dial_test {
// Off-screen LVGL host for native tests and emulated P4 applications.
// One display per process. All calls belong to the thread that created it.
class Surface {
public:
    static constexpr int side = puck::ui::diameter;
    struct alignas(4) Frame {
        uint16_t pixels[side * side];
    };

    // The host chooses where the frame lives and keeps it alive for this display.
    Surface(Frame& frame, puck::FaceView::OnPress);
    ~Surface();
    void show(const puck::Face& face);
    void onSettingsScroll(std::function<void(int)> scroll) { view.onSettingsScroll(std::move(scroll)); }
    void touchCommand(const char* line);
    const uint16_t* pixels() const { return buffer.pixels; }
    unsigned revision() const { return frame; }

private:
    void pointer(int x, int y, bool down);

    Frame& buffer;
    lv_display_t* display;
    lv_indev_t* touch;
    lv_point_t point{};
    bool pressed = false;
    unsigned frame = 0;
    puck::FaceView view;
};
} // namespace dial_test
