#pragma once
#include "buttons.h"
#include "face.h"
#include "panel.h"
#include <vector>

namespace sim {
struct Tap {
    puck::Key key = puck::Key::none;
    Tool tool = Tool::none;
    int count = 1; // A single pointer report can cross several list rows.
};

// One software display and event-driven pointer for Windows and headless tests.
class Display {
public:
    Display();
    ~Display();
    const uint32_t* render(const Dashboard& d, int rotation = 0);
    Tap touch(int x, int y, bool down);
    void cancelTouch();
    Tap tap(int x, int y);
    bool hover(int x, int y);

private:
    void pointer(int x, int y, lv_indev_state_t next);

    std::vector<uint32_t> pixels;
    lv_display_t* display;
    lv_indev_t* mouse;
    lv_point_t point{};
    lv_indev_state_t state = LV_INDEV_STATE_RELEASED;
    Tap pressed;
    bool hoverChanged = false;

    puck::FaceView face;
    PanelButtons buttons;
    const Dashboard* dashboard = nullptr;
    int angle = 0;
};
} // namespace sim
