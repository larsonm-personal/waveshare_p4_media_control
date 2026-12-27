#include "panel.h"
#include "signed_app.h"
#include "settings/import.h"
#include "storage/wheel_store.h"
#include "settings/setup.h"
#include "usb/link.h"
#include <esp_timer.h>
#include <esp_system.h>
#include <cstdio>

namespace maintenance::panel {
namespace {
using namespace update_view;
Hooks hooks;
Screen shown = Screen::room;
lv_obj_t* container;
lv_obj_t* percentage;
bool details;
int64_t since;

void pressed(lv_event_t* event) {
    if (shown != screen)
        return;
    auto action = Action(reinterpret_cast<uintptr_t>(lv_event_get_user_data(event)));
    switch (action) {
    case Lan:
    case Share:
    case Control:
        if (hooks.lanAction)
            hooks.lanAction(action);
        break;
    case Usb:
    case Drive:
        link::open(action == Usb ? Path::usb : Path::drive);
        break;
    case Cancel:
        if ((shown == Screen::armed || shown == Screen::login) && image.source == Path::lan)
            hooks.lanAction(action);
        else
            stop();
        break;
    case Approve:
        if (shown == Screen::review && !details)
            approveImage();
        else if (shown == Screen::wheelReview || shown == Screen::wifiReview)
            edits.approve();
        break;
    case Details:
        details = !details;
        break;
    case Back:
        screen = Screen::menu;
        break;
    case Room:
        screen = Screen::room;
        break;
    }
}

void draw() {
    lv_obj_clean(container);
    percentage = nullptr;
    char buf[72];
    const auto path = image.source;
    const auto& current = image.current;
    switch (shown) {
    case Screen::boot:
        line("Checking startup", 215, &lv_font_montserrat_28);
        line(current.version, 263, titleFont(), style.dial.accent);
        break;
    case Screen::menu:
        line("Setup & updates", 48, titleFont());
        std::snprintf(buf, sizeof(buf), "%s   /   %s", current.version, current.build);
        line(buf, 80, &lv_font_montserrat_16, style.dial.accent);

        if (hooks.lanAction)
            line("Settings via LAN or USB", 125, labelFont(), style.dial.secondary);
        else
            line("Settings and firmware via USB", 151, labelFont(), style.dial.secondary);
        for (const auto& item : controls(layout::menu)) {
            if ((item.action == Lan && !hooks.lanAction) ||
                (item.action == Usb && !link::enabled(Path::usb)) ||
                (item.action == Drive && !link::enabled(Path::drive)))
                continue;
            button(item);
        }
        break;
    case Screen::mounting:
        line("Preparing USB drive", 214, titleFont());
        break;

    case Screen::stopping:
        line("Stopping", 214, titleFont());
        break;
    case Screen::opening:
    case Screen::closing:
    case Screen::signingIn:
    case Screen::login:
    case Screen::armed:
    case Screen::copied:
        if (path == Path::lan) {
            hooks.lanPage(shown, details);
            break;
        }
        line(firmware::name(path), 128, &lv_font_montserrat_28);
        if (path == Path::drive && shown == Screen::armed) {
            line("Edit settings or Wi-Fi", 196, &lv_font_montserrat_20, style.dial.accent);
            line("or copy a firmware .bin", 235);
            line("Then eject on the PC", 278, labelFont(), style.dial.secondary);
        } else {
            line(shown == Screen::copied ? "File saved" : "Waiting for a file", 200, titleFont(),
                 style.dial.accent);
            line(shown == Screen::copied ? "Eject on the PC to review" : "Use the USB uploader", 247);
        }
        buttons(layout::transfer);
        break;
    case Screen::loadingSettings:
        line("Reading settings", 213, titleFont());
        break;
    case Screen::checkingSettings:
        line("Checking settings", 213, titleFont());
        break;
    case Screen::wheelReview:

    case Screen::wifiReview:
        edits.draw();
        break;
    case Screen::applying:
        line("Saving settings", 213, titleFont());
        break;
    case Screen::restarting:
        line("Saved. Restarting", 213, titleFont());
        break;
    case Screen::saving:
        line("Saving Wi-Fi", 213, titleFont());
        break;
    case Screen::review:
        review(image, details);
        break;
    case Screen::receiving:
    case Screen::reading:
    case Screen::installing:
        line(firmware::name(path), 110, titleFont());
        line(shown == Screen::installing ? "Verifying update"
             : shown == Screen::reading  ? "Reading drive"
             : path == Path::drive       ? "Copying to drive"
                                         : "Writing other slot",
             175);
        if (shown != Screen::installing || path == Path::drive)
            percentage = line("0%", 245, readoutFont(), style.dial.accent);
        if (shown != Screen::installing)
            buttons(layout::transfer);
        break;
    case Screen::failed:
        line(path == Path::drive ? "USB drive stopped" : "Update stopped", 146, &lv_font_montserrat_28,
             style.dial.warning);
        line(job.problem, 208);
        line(path == Path::drive ? "Check the file and try again" : "Current app retained", 252, labelFont(),
             style.dial.secondary);
        buttons(layout::failed);
        break;
    case Screen::reboot:
        line("Verified", 205, &lv_font_montserrat_28, style.dial.accent);
        line("Restarting", 253);
        break;
    case Screen::live:

    case Screen::room:
        lv_obj_add_flag(container, LV_OBJ_FLAG_HIDDEN);
        break;
    }
}

void tick(lv_timer_t*) {
    static bool lastDetails;
    const auto now = esp_timer_get_time() / 1000;
    const auto s = screen.load();
    if (s != shown) {
        shown = s;
        since = now;
        details = lastDetails = false;
        if (hooks.changed)
            hooks.changed(s);
        draw();
    }
    if (lastDetails != details) {
        lastDetails = details;
        draw();
    }
    static unsigned lastPercent;
    if (percentage && lastPercent != job.percent.load()) {
        lastPercent = job.percent;
        lv_label_set_text_fmt(percentage, "%u%%", lastPercent);
    }
    if (!percentage)
        lastPercent = 0;
    if (s == Screen::room)
        return;

    if (s == Screen::boot) {
        if (!signed_app::checking())
            screen = Screen::menu;
        return;
    }
    const auto elapsed = now - since;
    if ((s == Screen::reboot || s == Screen::restarting) && elapsed > 600) {
        std::printf("OTA restart\n");
        esp_restart();
    }
    if (s == Screen::review && image.source == Path::usb && !link::connected()) {
        stop("Disconnected");
        return;
    }
    const bool reviewing = s == Screen::review || s == Screen::wifiReview || s == Screen::wheelReview;
    const bool receiving = s == Screen::receiving || s == Screen::reading;
    if (elapsed > 120000 && (reviewing || receiving || (s == Screen::armed && image.source == Path::usb))) {
        stop("Review expired");
        return;
    }
    if (hooks.poll)
        hooks.poll(s, now);
}
} // namespace

bool active() {
    return shown != Screen::room || screen != Screen::room;
}
void turn(int steps) {
    if (shown == screen && (shown == Screen::review || shown == Screen::login))
        details = steps > 0;
}

void open() {
    if (active() || signed_app::checking())
        return;
    lv_obj_remove_flag(container, LV_OBJ_FLAG_HIDDEN);
    screen = Screen::menu;
}

void mount(lv_display_t* display, trial::WheelStore& storage, const puck::Theme& theme,
           const Hooks& services) {
    hooks = services;
    edits.wheel = &storage;
    image.current = firmware::running();
    setup::restore();
    screen = services.showAtBoot ? (signed_app::checking() ? Screen::boot : Screen::menu) : Screen::room;
    container = lv_obj_create(lv_display_get_screen_active(display));
    lv_obj_remove_style_all(container);
    lv_obj_set_size(container, 466, 466);
    lv_obj_remove_flag(container, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_style_bg_opa(container, LV_OPA_COVER, 0);

    if (screen == Screen::room)
        lv_obj_add_flag(container, LV_OBJ_FLAG_HIDDEN);
    update_view::mount(container, pressed, theme, storage.setupPages());
    tick(nullptr);
    lv_timer_create(tick, 50, nullptr);
}
} // namespace maintenance::panel
