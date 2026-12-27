#pragma once
#include "panel/buttons.h"
#include <hid_dial.h>
#include <utility>

namespace sim {
class HidDemo {
public:
    explicit HidDemo(puck::OutputLog log = {}) : dial(std::move(log)) {}
    void update(puck::Millis now) { dial.update(now); }
    void press(puck::Key key, Tool tool, puck::Millis now);
    void turn(int steps, puck::Millis now) { dial.turn(steps, now); }
    Dashboard snapshot(puck::Millis now) const;

private:
    HidDial dial;
};
} // namespace sim
