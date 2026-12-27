#pragma once
#include <denon/denon_dial.h>
#include "surface.h"

namespace trial {
// Only the LVGL owner touches this object. The test advances the sample
// clock explicitly so a slow host can't change when an observation expires.
class Monitor {
public:
    explicit Monitor(dial_test::Surface::Frame& frame);
    void begin();
    void finish(std::optional<denon::Reading> result);
    void input(const char* command);
    std::string state() const;
    bool pending() const { return dial.pending(); }
    const puck::Face& face() const { return dial.face; }
    const uint16_t* pixels() const { return screen.pixels(); }

private:
    puck::Millis now = 0;
    puck::DenonDial dial;
    dial_test::Surface screen;
};
} // namespace trial
