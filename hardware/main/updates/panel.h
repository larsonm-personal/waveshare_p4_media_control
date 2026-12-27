#pragma once
#include "session.h"
#include "update_view.h"

namespace trial {
class WheelStore;
}
namespace maintenance::panel {
// The board can run USB maintenance without a LAN listener or a console.
struct Hooks {
    bool showAtBoot{};
    void (*lanAction)(update_view::Action){};
    void (*lanPage)(Screen, bool details){};
    void (*changed)(Screen){};
    void (*poll)(Screen, int64_t now){};
};
void mount(lv_display_t* display, trial::WheelStore& storage, const puck::Theme& theme,
           const Hooks& services = {});
void open();
bool active();
void turn(int steps);
} // namespace maintenance::panel
