#pragma once

namespace knob {
// Start after the touch driver has installed the GPIO interrupt service.
void start();
int takeSteps();
#if defined(PUCK_OTA_DEMO) || defined(PUCK_BOARD_RELEASE)
bool takePowerPress();
#endif
} // namespace knob
