#include "signed_app.h"
#include <install.h>
#include <esp_system.h>
#include <esp_timer.h>
#include <cstdio>

#include "release_info.h" // Generated before each signed build.
#ifdef PUCK_BOARD_RELEASE
#define PUCK_PROFILE "board"
#define PUCK_CHANNEL "Stable"
#else
#define PUCK_PROFILE "ota-simulator"
#define PUCK_CHANNEL "Test"
#endif

namespace firmware {
__attribute__((section(".rodata_custom_desc"), used, aligned(4)))
const Release release{magic,
                      1,
                      sizeof(Release),
                      2,
                      1,
                      1,
                      0,
                      "Waveshare P4 Knob 1.75",
                      PUCK_PROFILE,
                      PUCK_CHANNEL,
                      PUCK_BUILD_UTC,
                      PUCK_BUILD_NOTE};
}

namespace signed_app {
namespace {
bool checkingBoot, loaded, refreshed;
int64_t started;

void check(lv_timer_t* timer) {
    const auto elapsed = (esp_timer_get_time() - started) / 1000;
    if (elapsed >= 2500 && refreshed && loaded && lv_indev_get_next(nullptr)) {
        if (!firmware::confirm())
            esp_restart();
        std::printf("OTA confirmed %s\n", firmware::runningSlot());
        checkingBoot = false;
        lv_timer_delete(timer);
    } else if (elapsed >= 8000) {
        esp_restart(); // Leave the image pending so the bootloader rolls back.
    }
}
} // namespace

bool checking() {
    return checkingBoot;
}

void watchBoot(lv_display_t* display, bool settingsOk) {
    const auto current = firmware::running();
    checkingBoot = firmware::pending();
    std::printf("OTA boot %s %s %s pending=%d\n", current.version, current.build, firmware::runningSlot(),
                checkingBoot);
    if (!checkingBoot)
        return;

    loaded = settingsOk;
    started = esp_timer_get_time();
    lv_display_add_event_cb(display, [](lv_event_t*) { refreshed = true; }, LV_EVENT_FLUSH_FINISH, nullptr);
    lv_timer_create(check, 50, nullptr);
}
} // namespace signed_app
