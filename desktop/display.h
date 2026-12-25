#pragma once
#include "panel.h"
#include <vector>

namespace sim {
// One software display, shared by the Windows presenter and headless tests.
class Display {
public:
    Display();
    const uint32_t* render(const Dashboard& d, int rotation = 0, Tool hover = Tool::none);
private:
    std::vector<uint32_t> pixels;
    lv_display_t* display;
    const Dashboard* dashboard = nullptr;
    int angle = 0;
    Tool tool = Tool::none;
};
} // namespace sim
