#pragma once
#include "dashboard.h"
#include <lvgl.h>

namespace sim {
enum class Tool {
    none,
    quieter,
    louder,
    scrollUp,
    scrollDown,
    motion,
    power,
    dark,
    advance,
    plugTest,
    retry,
    prevSwitch,
    nextSwitch,
    normal,
    slow,
    lost,
    stale,
    stuck,
    closePicker,
    bluetooth,
    lan,
    phone,
    shield,
    pairRequest,
    badCode,
    clickerTap,
    holdKey,
    clickerLink,
    playerLink,
    testPlay,
    testNext,
    testPrevious,
    testVolume,
    input,
    sound,
    compression,
    dynamicVolume,
    remote,
    loss,
    link,
    standby,
    armStep,
    cancelStep
};

// Each slot owns one LVGL button and label for the lifetime of the screen.
class PanelButtons {
public:
    PanelButtons(lv_obj_t* screen, Tool& pressed);
    void show(const Dashboard& dashboard);

private:
    struct Slot {
        lv_obj_t* button{};
        lv_obj_t* label{};
        Tool action = Tool::none;
    };
    std::array<Slot, 8> slots;
};
} // namespace sim
