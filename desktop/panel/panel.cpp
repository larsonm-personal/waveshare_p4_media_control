#include "panel.h"
#include "ui/touch.h"
#include "paint.h"
#include <cmath>

namespace sim {
using namespace puck;
namespace {
void bezel(const Paint& p, int rotation) {
    p.circle(cx, cy + 8, rim + 3, 0x070a0e);
    p.circle(cx, cy, rim, 0x343c45, 0x7b848e);
    p.circle(cx, cy, rim - 3, 0x171c23, 0x0d1218);
    for (int i = 0; i < 120; ++i) {
        const int angle = (i * 3 + 270 + rotation) % 360;
        p.arc(cx, cy, 261, i % 5 == 0 ? 17 : 10, angle, (angle + 1) % 360,
              i == 0 ? p.theme.accent : (i % 5 == 0 ? 0x7d8891 : 0x394450));
    }
    p.circle(cx, cy, 241, 0x040608, 0x59636e);
    p.circle(cx, cy, 235, 0x000000, 0x1b262e);
}

void label(const Paint& p, int y, const std::string& text, const lv_font_t& font, Ink ink) {
    p.text(784, y, 300, text, font, ink, LV_TEXT_ALIGN_LEFT);
}

void row(const Paint& p, int y, const char* title, const std::string& value) {
    p.text(696, y, 124, title, lv_font_montserrat_14, soft, LV_TEXT_ALIGN_LEFT);
    p.text(846, y, 176, value, lv_font_montserrat_16, white, LV_TEXT_ALIGN_RIGHT);
    p.box(634, y + 21, 300, 1, 0, 0x2a333d);
}
void demoScreen(const Paint& p, const DemoTv& tv) {
    static constexpr const char* apps[] = {"Movies", "Travel", "Sports", "Nature"};
    static constexpr Ink colors[] = {0x234054, 0x23483f, 0x473657, 0x57402e};
    p.box(634, 126, 300, 175, 16, 0x090f15);
    if (tv.otherInput) {
        p.text(784, 192, 266, "Blu-ray", lv_font_montserrat_28, white);
        p.text(784, 235, 266, "Receiver input   /   BD", lv_font_montserrat_16, soft);
    } else if (!tv.awake) {
        p.text(784, 214, 220, LV_SYMBOL_POWER "   Standby", lv_font_montserrat_18, soft);
    } else if (tv.opened) {
        p.box(642, 134, 284, 159, 12, colors[tv.focus]);
        p.text(784, 180, 234, apps[tv.focus], lv_font_montserrat_28, white);
        p.text(784, 238, 220,
               std::string(tv.playing ? LV_SYMBOL_PLAY : LV_SYMBOL_PAUSE) + "    Clip " +
                   std::to_string(tv.clip),
               lv_font_montserrat_18, mint);
    } else {
        for (int i = 0; i < 4; ++i) {
            const int x = 644 + 143 * (i % 2), y = 136 + 81 * (i / 2);
            const bool selected = i == tv.focus;
            p.box(x, y, 137, 74, 10, selected ? mint : colors[i]);
            p.text(x + 68, y + 37, 130, apps[i], lv_font_montserrat_18, selected ? 0x09261f : white);
        }
    }
}
} // namespace

bool onRim(int x, int y) {
    const int dx = x - cx, dy = y - cy;
    const int r2 = dx * dx + dy * dy;
    return r2 >= ui::radius * ui::radius && r2 <= rim * rim;
}

void Drag::begin(int x, int y) {
    last = std::atan2(y - cy, x - cx);
    remainder = 0;
}

int Drag::move(int x, int y) {
    constexpr double turn = 6.283185307179586;
    if (std::hypot(x - cx, y - cy) < ui::radius) {
        last.reset();
        remainder = 0;
        return 0;
    }
    const double current = std::atan2(y - cy, x - cx);
    if (last)
        remainder += std::remainder(current - *last, turn);
    last = current;
    const int steps = static_cast<int>(remainder / (turn / 60));
    remainder -= steps * (turn / 60);
    return steps;
}

void drawPanel(lv_layer_t* layer, const Dashboard& d, int rotation) {
    const Paint p{layer, 0, 0, d.face.settings.theme};
    p.box(0, 0, width, height, 0, 0x10151b);
    p.box(604, 0, 360, height, 0, 0x171f28);
    p.box(604, 0, 1, height, 0, 0x28303b);
    bezel(p, rotation);
    const bool live = d.face.readOnly();
    const bool trial = d.face.view == View::step;
    const bool pad = d.face.standaloneKeypad;
    const char* hint = "Tap the center to play or pause. Turn the rim for volume.";
    if (!d.face.controls.playback)
        hint = "Select Scenes to choose a source.";
    if (!d.audioSummary.empty())
        hint = d.audioSummary.c_str();
    if (!d.hint.empty())
        hint = d.hint.c_str();
    if (!pad && d.face.view == View::keypad)
        hint = "Back and Home go to the player. Tap Done to return to the dial.";
    if (d.face.view == View::scenes)
        hint = d.face.canTurnOff ? "Choose a scene or tap Home to return without switching."
                                 : "Choose a scene to start.";
    if (d.retry)
        hint = d.fault ? "Set the switch to normal, then click Retry scene."
                       : "Click Retry scene to check the room again.";
    if (d.face.view == View::settings) {
        switch (d.face.displaySave) {
        case DisplaySave::hidden:
            hint = "Scroll or drag vertically. Tap a row to change it for this session.";
            break;
        case DisplaySave::ready:
            hint = d.face.list.first == d.face.list.last()
                       ? "Tap Save display to keep these choices after restart."
                       : "Scroll down to save your display choices for next time.";
            break;
        case DisplaySave::saved:
            hint = "The simulator will use these display settings next time.";
            break;
        case DisplaySave::failed:
            hint = "Changes still work here. Check the local file and folder.";
            break;
        }
    }
    if (d.face.view == View::switches)
        hint = "Only Try draft runs a scene. All equipment is simulated.";
    if (d.face.view == View::browser && !d.hidDemo)
        hint = "Offline IR preview. Scroll or drag to browse. No signals are sent.";
    if (d.face.screen == Screen::dark)
        hint = "Shake, click the screen or turn the dial to wake.";
    if (d.face.screen == Screen::asleep)
        hint = "Deep sleep. Press Wake to resume.";
    if (d.dialDemo && d.face.screen == Screen::dark)
        hint = "Try Remote -2 dB, then turn the dial. A tap only wakes the screen.";
    else if (d.dialDemo && d.hint.empty())
        hint = d.face.controls.volume ? "Turn the rim, tap +/- or press M to mute. All changes are simulated."
                                      : "Volume controls need a receiver reading.";
    if (live)
        hint = d.hint.empty() ? "Read-only session. Device controls are disabled." : d.hint.c_str();
    if (trial)
        hint = d.face.controls.volume ? "Turn down or tap the lower sector once. Turn up or Esc to cancel."
               : d.stepDemo           ? "Offline rehearsal. No receiver is connected."
                                      : "Live Denon trial. Check the main-zone level on the receiver.";
    if (d.switchPicker)
        hint = "Choose a mode to replace the current switch test.";
    p.text(cx, 598, 570, hint, lv_font_montserrat_14, soft);

    p.circle(639, 41, 4, (live || trial || pad || d.dialDemo) && !d.connected ? coral : mint);
    const char* mode = d.face.screen == Screen::awake  ? "SIMULATOR"
                       : d.face.screen == Screen::dark ? "SIMULATOR   /   DARK"
                                                       : "SIMULATOR   /   ASLEEP";
    const std::string title = pad         ? d.face.source
                              : d.hidDemo ? "BLUETOOTH   /   SIMULATED"
                              : d.dialDemo
                                  ? "DENON SIM   /   " + std::to_string(d.dialDemo->requests) + " SENT"
                              : d.stepDemo                                ? "DENON   /   OFFLINE TRIAL"
                              : trial                                     ? "DENON   /   LIVE TRIAL"
                              : live                                      ? d.face.observer
                              : d.fault && d.face.screen == Screen::awake ? "SIM   /   " + d.plugTest
                                                                          : mode;
    p.text(791, 41, 280, title, lv_font_montserrat_12, mint, LV_TEXT_ALIGN_LEFT, 2);
    label(p, 85,
          pad                   ? (d.tvScreen ? "Demo TV" : "Android TV")
          : d.hidDemo           ? "Media keys"
          : d.dialDemo || trial ? "Main zone"
          : d.switchPicker      ? "Switch test"
                                : "Media puck",
          lv_font_montserrat_32, white);
    if (d.tvScreen)
        demoScreen(p, *d.tvScreen);
    else if (d.hidDemo && !d.hidDemo->comparison.empty()) {
        p.box(634, 126, 300, 175, 16, 0x102e30);
        p.text(784, 161, 268, d.hidDemo->peer + "   /   Bluetooth", lv_font_montserrat_16, mint);
        p.text(784, 213, 272, d.hidDemo->comparison, lv_font_montserrat_36, white, LV_TEXT_ALIGN_CENTER, 3);
        p.text(784, 267, 272, "Pair with Media Puck?", lv_font_montserrat_16, white);
    } else {
        int y = 147;
        for (const auto& item : d.rows) {
            row(p, y, item.label.c_str(), item.value);
            y += 43;
        }
    }
    const bool warnNote = d.face.warning && d.face.notice == d.note;
    label(p, 337, d.status, lv_font_montserrat_22, d.face.warning && !warnNote ? coral : mint);
    label(p, 368, d.note, lv_font_montserrat_14, warnNote ? coral : soft);
    if (pad) {
        const bool linked = !d.extraRows[0].label.empty();
        if (linked) {
            row(p, 422, d.extraRows[0].label.c_str(), d.extraRows[0].value);
            row(p, 465, d.extraRows[1].label.c_str(), d.extraRows[1].value);
        }
        if (d.tvScreen)
            return;
        const int y = linked ? 516 : 435;
        row(p, y, "Navigate", "Arrow keys");
        row(p, y + 42, "OK  /  Back", "Enter  /  Esc");
        row(p, y + 84, "Play / Pause", "Space");
        return;
    }
    if (d.hidDemo && d.face.view == View::browser) {
        row(p, 481, "Button input", "Clicker   " LV_SYMBOL_RIGHT "   Puck");
        row(p, 524, "Media keys", "Puck   " LV_SYMBOL_RIGHT "   Player");
        row(p, 567, "Phone audio", "Phone   " LV_SYMBOL_RIGHT "   Denon");
        return;
    }
    if (trial) {
        label(p, 493, "One decrease only", lv_font_montserrat_18, white);
        label(p, 527, d.stepDemo ? "Restart to try another step." : "The level must match the front panel.",
              lv_font_montserrat_14, soft);
        label(p, 551, "No power, input or mute changes.", lv_font_montserrat_14, soft);
        return;
    }
    if (live) {
        if (!d.extraRows[0].label.empty()) {
            int top = 427;
            for (const auto& control : d.extraRows) {
                row(p, top, control.label.c_str(), control.value);
                top += 43;
            }
            return;
        }
        label(p, 451, "Read-only session", lv_font_montserrat_18, white);
        label(p, 486, "The dial shows reported values.", lv_font_montserrat_14, soft);
        label(p, 510, "Missing fields stay blank.", lv_font_montserrat_14, soft);
        if (!d.retry) {
            label(p, 598, "Run without flags to simulate.", lv_font_montserrat_14, soft);
            return;
        }
        p.text(706, 587, 144, "Press R or click", lv_font_montserrat_14, soft);
    }
}
} // namespace sim
