#ifdef PUCK_LIVE_ROOM
#include "live_transport.h"
#elif defined(PUCK_DENON_LOOPBACK)
#include "board_receiver.h"
#elif defined(PUCK_DENON_STEP_DEMO)
#include "step/board_step.h"
#elif defined(PUCK_HID_DEMO)
#include "board_hid.h"
#elif defined(PUCK_BOARD_RELEASE)
#include "board_idle.h"
#include "updates/panel.h"
#include "usb/link.h"
#include "settings/account.h"

// This factory profile has no provisioned Wi-Fi station.
namespace maintenance::account {
ha_enrollment::Enrollment session([](const std::string&, const char*) -> ha_enrollment::Discovery {
    return {"Wi-Fi not connected", {}};
});
} // namespace maintenance::account
#else
#include "board_room.h"
#include "storage/display_nvs.h"
#endif
#ifdef PUCK_OTA_DEMO
#include "trial.h"
#include "equipment/room_memory.h"
#include "storage/wheel_store.h"
#endif
#if defined(PUCK_BOARD_RELEASE) || defined(PUCK_OTA_DEMO)
#include "updates/signed_app.h"
#endif
#include <face.h>
#include <knob_board.h>
#include <knob_wireless.h>
#include <esp_log.h>
#include <esp_timer.h>
#include "knob.h"
#ifdef PUCK_STATION_INFO
#include "settings/network_info.h"
#endif

#ifndef CONFIG_ESP_BOARD_ESP32_P4_KNOB_TOUCH_AMOLED_1_75
#error "Select esp32_p4_knob_touch_amoled_1_75 with idf.py bmgr first"
#endif

namespace {
constexpr char tag[] = "puck";
static_assert(KNOB_BOARD_LCD_H_RES == puck::ui::diameter && KNOB_BOARD_LCD_V_RES == puck::ui::diameter);

#ifndef PUCK_LIVE_ROOM
puck::Millis nowMs() {
    return esp_timer_get_time() / 1000;
}

// Construct under the adapter lock. All later calls come from the LVGL task.
void mount(lv_display_t* display) {
#ifdef PUCK_DENON_LOOPBACK
    static trial::BoardReceiver source(nowMs());
#elif defined(PUCK_DENON_STEP_DEMO)
    static trial::BoardStep source(nowMs());
#elif defined(PUCK_HID_DEMO)
    static trial::BoardHid source(nowMs());
#elif defined(PUCK_BOARD_RELEASE)
    static IdleDial source(nowMs());
#elif defined(PUCK_OTA_DEMO)
    static trial::WheelStore storage;
    auto settings = storage.boot();
    const auto room = ota_trial::recallRoom(settings);
    static trial::BoardRoom source(nowMs(), storage, std::move(settings), room ? &*room : nullptr);
#else
    static trial::DisplayNvs storage;
    static trial::BoardRoom source(nowMs(), storage, sim::factoryDial());
#endif
#ifdef PUCK_BOARD_RELEASE
    static auto& dial = source;
    static auto& storage = source.wheel();
#else
    static auto& dial = source.dial;
#ifdef PUCK_OTA_DEMO
    dial.keyboard.configure(dial.face, dial.defaults, dial.defaults.shortcuts,
                            [](const auto& shortcuts) { return storage.saveShortcuts(shortcuts); });
#endif
#endif
#if !defined(PUCK_HID_DEMO) && !defined(PUCK_DENON_STEP_DEMO)
    dial.power.allowSleep = false; // Panel blanking only. CPU sleep needs verified hardware wake.
#endif
#if defined(PUCK_OTA_DEMO) || defined(PUCK_BOARD_RELEASE)
    dial.face.resetStockFiles = true;
    if (storage.restoreFailed())
        dial.face.restore = puck::Restore::failed;
#endif
    auto* screen = lv_display_get_screen_active(display);
    lv_obj_set_style_bg_color(screen, lv_color_black(), 0);
    static auto redraw = [](puck::FaceView& target, [[maybe_unused]] bool invalidate = true) {
        target.show(dial.face);
#ifdef PUCK_OTA_DEMO
        ota_trial::publish(dial.face, invalidate);
        ota_trial::rememberRoom(dial);
#endif
    };
    static puck::FaceView view(screen, 0, 0, [](puck::Key key) {
        dial.press(key, nowMs());
        redraw(view);
    });
#if !defined(PUCK_HID_DEMO) && !defined(PUCK_DENON_STEP_DEMO)
    view.onSettingsScroll([](int pixels) {
#ifdef PUCK_BOARD_RELEASE
        if (signed_app::checking())
            return;
#endif
        if (!dial.power.accept(nowMs(), puck::Key::none))
            return;
        dial.face.list.scrollPixels(pixels);
        redraw(view);
    });
#endif
#ifdef PUCK_STATION_INFO
    dial.face.network.emplace();
    dial.face.syncSettings();
#endif
    view.show(dial.face);
#if defined(PUCK_BOARD_RELEASE) || defined(PUCK_OTA_DEMO)
    signed_app::watchBoot(display, source.settingsOk());
#endif
    static auto rotate = [](int steps) {
        if (steps && dial.turn(steps, nowMs()))
            redraw(view);
    };
#ifdef PUCK_OTA_DEMO
    ota_trial::start(display, dial, storage, view, rotate);
#elif defined(PUCK_BOARD_RELEASE)
    if (maintenance::link::enabled(firmware::Source::usb) ||
        maintenance::link::enabled(firmware::Source::drive))
        maintenance::panel::mount(display, storage, dial.face.settings.theme);
#endif
    lv_timer_create(
        [](lv_timer_t*) {
            const int steps = knob::takeSteps();
#ifdef PUCK_BOARD_RELEASE
            if (knob::takePowerPress() && !maintenance::panel::active() &&
                (maintenance::link::enabled(firmware::Source::usb) ||
                 maintenance::link::enabled(firmware::Source::drive))) {
                if (dial.power.screen == puck::Screen::dark) {
                    dial.press(puck::Key::wake, nowMs());
                    redraw(view);
                } else {
                    maintenance::panel::open();
                }
            }
            if (maintenance::panel::active()) {
                if (steps)
                    maintenance::panel::turn(steps);
                return;
            }
#elif defined(PUCK_OTA_DEMO)
            // Drain the edge even during setup. It must never confirm a dialog
            // or be replayed on the first local screen after an update.
            if (knob::takePowerPress() && !ota_trial::active()) {
                const auto now = nowMs();
                const bool dark = dial.power.screen == puck::Screen::dark;
                dial.press(puck::Key::power, now);
                dial.worker.output.line(now,
                                        dark ? "PWR woke the display" : "PWR pressed. Display already awake");
                redraw(view);
            }
            if (ota_trial::active() && !ota_trial::sharing()) {
                if (steps)
                    ota_trial::turn(steps);
                return;
            }
#endif
            rotate(steps);
        },
        16, nullptr);
    lv_timer_create(
        [](lv_timer_t*) {
#ifdef PUCK_OTA_DEMO
            if (ota_trial::sharing()) {
                // The live session owns UART. Only the simulated room needs ticking.
                const auto screen = dial.face.screen;
                const auto page = dial.face.view;
                const auto title = dial.face.choices.title;
                if (dial.tick(nowMs()))
                    return redraw(view, screen != dial.face.screen || page != dial.face.view ||
                                            title != dial.face.choices.title);
            } else if (!ota_trial::active()) {
                const auto now = nowMs();
                if (source.tick(now, ota_trial::roomInput(now)))
                    view.show(dial.face);
            } else
                return;
            ota_trial::rememberRoom(dial);
#else
#ifdef PUCK_BOARD_RELEASE
            if (maintenance::panel::active())
                return;
#endif
            bool changed = source.tick(nowMs());
#ifdef PUCK_STATION_INFO
            if (maintenance::refreshNetwork(dial.face, nowMs()))
                changed = true;
#endif
            if (changed)
                view.show(dial.face);
#endif
        },
        125, nullptr);
}
#endif
} // namespace

extern "C" void app_main() {
#ifdef PUCK_LIVE_ROOM
    ESP_LOGI(tag, "Live room. Waiting for equipment readings.");
#elif defined(PUCK_DENON_LOOPBACK)
    ESP_LOGI(tag, "Read-only Denon loopback. No radio or live equipment.");
#elif defined(PUCK_DENON_STEP_DEMO)
    ESP_LOGI(tag, "One step on simulated Denon loopback. No radio or live equipment.");
#elif defined(PUCK_HID_DEMO)
    ESP_LOGI(tag, "Simulated Bluetooth peers. No radio or live equipment.");
#elif defined(PUCK_BOARD_RELEASE)
    ESP_LOGI(tag, "Media puck. No equipment linked.");
#else
    ESP_LOGI(tag, "Simulated room. No live equipment commands.");
#endif
    ESP_ERROR_CHECK(knob_board_prepare());
    // The vendor default starts the 466 x 466 AMOLED, touch and LVGL task.
    auto* display = knob_board_display_start(nullptr);
    ESP_ERROR_CHECK(display ? ESP_OK : ESP_FAIL);
    knob::start();
#ifdef PUCK_LIVE_ROOM
    ESP_ERROR_CHECK(knob_board_display_brightness_set(40));
    live_room::serve(display);
#else
    ESP_ERROR_CHECK(knob_board_display_lock(-1) ? ESP_OK : ESP_ERR_TIMEOUT);
    mount(display);
    knob_board_display_unlock();
    ESP_ERROR_CHECK(knob_board_display_brightness_set(40));

#if !defined(PUCK_DENON_LOOPBACK) && !defined(PUCK_HID_DEMO) && !defined(PUCK_DENON_STEP_DEMO) &&            \
    !defined(PUCK_OTA_DEMO)
    // Bring up only the coprocessor link. The display works without a network.
    const auto result = knob_wireless_init();
    if (result != ESP_OK)
        ESP_LOGW(tag, "Wireless link unavailable (%s)", esp_err_to_name(result));
#endif
#endif
}
