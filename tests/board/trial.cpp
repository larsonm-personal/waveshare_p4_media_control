// Board fixture only. The maintenance panel owns local choices. The virtual
// browser and PC run on ESP-EMU's loopback, SD and UART peripherals.
#include "trial.h"
#include "clients/console.h"
#include "clients/host.h"
#include "equipment/ha_room.h"
#include "peripherals/station.h"
#include "updates/panel.h"
#include "settings/import.h"
#include "webmin/server.h"
#include <display/dial_vectors.h>
#include <esp_timer.h>
#include <face.h>
#include <keyboard_probe.h>
#include <ui/navigation.h>
#include <cstdio>
#include <string_view>

namespace ota_trial {
using namespace maintenance;
namespace {
sim::DemoDial* room;
lv_obj_t* stopSharing;
constexpr const char* states[] = {"boot",
                                  "menu",
                                  "armed",
                                  "receiving",
                                  "copied",
                                  "reading",
                                  "review",
                                  "installing",
                                  "failed",
                                  "reboot",
                                  "room",
                                  "opening",
                                  "login",
                                  "signingIn",
                                  "closing",
                                  "wifiReview",
                                  "saving",
                                  "mounting",
                                  "wheelReview",
                                  "applying",
                                  "restarting",
                                  "loadingSettings",
                                  "checkingSettings",
                                  "stopping",
                                  "live"};

void report(Screen s) {
    const auto path = image.source;
    if (s == Screen::boot || s == Screen::menu || s == Screen::room) {
        std::printf("OTA state %s\n", states[int(s)]);
        if (s == Screen::room && !room->defaults.switchLinks.empty())
            std::puts("OTA linked available");
    } else {
        std::printf("OTA state %s %u %s\n", states[int(s)], unsigned(path), firmware::name(path));
    }
    if (s == Screen::review) {
        std::printf("OTA offer %s %s %s %u\n", image.file.kind, image.file.image.version,
                    image.file.image.build, unsigned(image.file.length));
        // Only report bytes decoded by the host. Once ejected the drive
        // has no reply channel. Its local review goes to the monitor.
        if (path == Path::drive)
            std::printf("OTA monitor %s\n", image.json().c_str());
        else if (!pc.pcReply.empty())
            std::printf("OTA preview %s\n", pc.pcReply.c_str());
    }
    if (s == Screen::wheelReview)
        std::printf("OTA wheel review %s\n", edits.changed.c_str());
    if (s == Screen::failed)
        std::printf("OTA error %s\n", job.problem);

    if (s == Screen::live) {
        lv_label_set_text(lv_obj_get_child(stopSharing, 0),
                          webmin::display.control ? "Control  /  Stop" : "Viewing  /  Stop");
        lv_obj_remove_flag(stopSharing, LV_OBJ_FLAG_HIDDEN);
    } else if (s == Screen::room) {
        lv_obj_add_flag(stopSharing, LV_OBJ_FLAG_HIDDEN);
        room->power.accept(esp_timer_get_time() / 1000, puck::Key::wake);
    }
}

} // namespace

void keyboardInput(std::string_view packet, puck::Millis now) {
    static trial::KeyboardProbe keyboard;
    const auto priorView = room->face.view;
    const auto held = keyboard.ctrl;
    const auto plain = keyboard.event(packet);
    if (held != keyboard.ctrl)
        room->keyboard.control(room->face, keyboard.ctrl, now);
    if (keyboard.shortcut) {
        const auto& key = *keyboard.shortcut;
        room->shortcut({key.usage, key.ctrl, key.shift}, now);
    } else if (plain && *plain) {
        const auto key = puck::keyboardNavigation(room->face, *plain);
        if (key != puck::Key::none)
            room->press(key, now);
    } else {
        if (packet == "array" || packet == "bitmap" || packet == "drop")
            std::puts(keyboard.status.c_str());
        // A modifier edge alone must not invalidate the next Webmin tap.
        if (priorView == room->face.view)
            return;
    }
    webmin::display.view->show(room->face);
    publish(room->face, true);
}

bool sharing() {
    return screen == Screen::live;
}
bool active() {
    return panel::active();
}
void turn(int steps) {
    panel::turn(steps);
}

void publish(const puck::Face& face, bool invalidate) {
    if (sharing())
        webmin::portal.publish(puck::liveVectors(face), webmin::display.control, invalidate);
}

const char* roomInput(puck::Millis now) {
    webmin::display.outlets = room->worker.outlets ? &room->worker.seen() : nullptr;
    webmin::display.now = now;
    // A chord can enqueue four reports at once. Drain press and release
    // together instead of charging one 125 ms room tick for every transition.
    const char* line = nullptr;
    for (unsigned i = 0; i < 8; ++i) {
        line = readLine();
        if (!line || std::string_view(line).substr(0, 4) != "kbd ")
            break;
        keyboardInput(line + 4, now);
        line = nullptr;
    }
    if (line && lan::linkedEvent(*room, line, now))
        return nullptr;
    if (station::roomEvent(*room, line ? line : "", now))
        return nullptr;
    return line;
}

void start(lv_display_t* display, sim::DemoDial& dial, trial::WheelStore& storage, puck::FaceView& view,
           void (*rotate)(int)) {
    webmin::display.view = &view;
    webmin::display.rotate = rotate;
    room = &dial;
    const auto& face = dial.face;
    // Preserve the boot frame for previews while the live dial changes.
    static const auto snapshot = puck::Face{face};
    webmin::display.snapshot = &snapshot;
    webmin::display.live = &face;
    webmin::display.receiver = &dial.devices.receiver();
    const auto now = static_cast<puck::Millis>(esp_timer_get_time() / 1000);
    const auto state = sim::buttonState(dial.worker, dial.devices.receiver(), now);
    const auto feedback = sim::Buttons::feedback(dial.worker.goals, now);
    const puck::HomePreview preview{dial.defaults, state, feedback, now, false};
    webmin::display.vectors = puck::dialVectors(snapshot, preview, &dial.defaults);
    const auto& theme = face.settings.theme;
    // This local overlay is outside the shared face and its tap map.
    stopSharing = lv_button_create(lv_display_get_screen_active(display));
    lv_obj_set_size(stopSharing, 138, 30);
    lv_obj_align(stopSharing, LV_ALIGN_TOP_MID, 0, 8);
    lv_obj_set_style_bg_color(stopSharing, lv_color_hex(theme.warning), 0);
    lv_obj_set_style_pad_all(stopSharing, 0, 0);
    lv_obj_add_flag(stopSharing, LV_OBJ_FLAG_HIDDEN);
    auto* label = lv_label_create(stopSharing);
    lv_obj_set_style_text_color(label, lv_color_black(), 0);
    lv_obj_center(label);
    lv_obj_add_event_cb(stopSharing, [](lv_event_t*) { job.cancel = true; }, LV_EVENT_CLICKED, nullptr);

    panel::mount(display, storage, theme,
                 {true, [](update_view::Action action) { lanAction(*room, action); }, webmin::draw, report,
                  [](Screen shown, int64_t now) { poll(*room, shown, now); }});
    std::printf("OTA theme %s\n", update_view::style.css().c_str());
}
} // namespace ota_trial
