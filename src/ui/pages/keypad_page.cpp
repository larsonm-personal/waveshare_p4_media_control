#include "ui/keypad.h"
#include "ui/pages.h"

namespace puck::ui {
namespace {
const char* symbol(Key key) {
    switch (key) {
    case Key::navUp:
        return LV_SYMBOL_UP;
    case Key::navDown:
        return LV_SYMBOL_DOWN;
    case Key::navLeft:
        return LV_SYMBOL_LEFT;
    case Key::navRight:
        return LV_SYMBOL_RIGHT;
    case Key::previous:
        return LV_SYMBOL_PREV;
    case Key::next:
        return LV_SYMBOL_NEXT;
    case Key::select:
        return "OK";
    case Key::navBack:
    case Key::back:
        return "Back";
    case Key::navHome:
    case Key::home:
        return "Home";
    default:
        return "";
    }
}

void drawKeypad(const Paint& p, const Face& face, const TapMap& taps) {
    const auto& pad = taps.keypad;
    const auto& done = pad.regions.done;
    const auto& transport = pad.regions.transport;
    p.circle(0, 0, 227, p.theme.background.value_or(0x0d171f), p.theme.border.value_or(0x273944));
    if (face.standaloneKeypad) {
        p.text(0, -183, 234, face.source, lv_font_montserrat_16,
               face.warning ? p.theme.warning : p.theme.accent, LV_TEXT_ALIGN_CENTER, 1);
    } else {
        p.box(done.x - done.width / 2, done.y - done.height / 2, done.width, done.height,
              p.corner(done.height / 2), p.theme.button.value_or(0x1d3941));
        const std::string label =
            face.controls.navigation ? std::string("Done  /  ") + name(face.active) : "Done";
        p.text(done.x, done.y, done.width - 12, label, lv_font_montserrat_16, p.theme.accent,
               LV_TEXT_ALIGN_CENTER);
    }
    for (size_t i = 0; i < pad.keys.size(); ++i) {
        const auto& button = pad.regions.circles[i];
        const auto key = pad.keys[i];
        if (key == Key::none)
            continue;
        const bool named = key == Key::home || key == Key::back || key == Key::navHome || key == Key::navBack;
        const bool enabled = taps.padEnabled(key);
        const bool lit = enabled && (face.highlight == key || key == Key::select);
        const Ink fill =
            lit ? p.theme.accent : p.theme.button.value_or(button.x && button.y ? 0x192733 : 0x1d3941);
        const Ink ink = !enabled ? 0x5c7180 : lit ? p.theme.onAccent.value_or(0x0a211e) : p.theme.text;
        p.circle(button.x, button.y, button.radius, enabled ? fill : 0x162029,
                 face.highlight == key && enabled ? std::optional{p.theme.text} : std::nullopt);
        p.text(button.x, button.y, button.radius * 2 - 6, symbol(key),
               named ? p.labelFont() : lv_font_montserrat_28, ink);
    }
    if (face.remote == RemoteState::active) {
        p.text(transport.x, transport.y, transport.width, LV_SYMBOL_BLUETOOTH "  Direct control",
               lv_font_montserrat_16, p.theme.warning);
        return;
    }
    if (pad.transport == Key::none)
        return;
    const bool media = taps.bottom != Key::none;
    const bool lit = media && face.highlight == taps.bottom;
    p.box(transport.x - transport.width / 2, transport.y - transport.height / 2, transport.width,
          transport.height, p.corner(transport.height / 2),
          lit     ? p.theme.accent
          : media ? p.theme.highlight.value_or(0x16423c)
                  : 0x162029);
    const char* label = pad.transport == Key::playOnly    ? LV_SYMBOL_PLAY "   Play"
                        : pad.transport == Key::pauseOnly ? LV_SYMBOL_PAUSE "   Pause"
                                                          : LV_SYMBOL_PLAY " " LV_SYMBOL_PAUSE
                                                                           "   Play / Pause";
    p.text(transport.x, transport.y, transport.width - 12, label, lv_font_montserrat_16,
           lit     ? p.theme.onAccent.value_or(0x0a211e)
           : media ? p.theme.accent
                   : p.theme.secondary);
}
} // namespace

Page keypadPage(const Face& face) {
    TapMap taps;
    taps.layout = TapMap::Layout::keypad;
    taps.keypad = face.pages.keypad;
    taps.navigation = face.controls.navigation;
    taps.playerFilter = face.playerFilter;
    taps.playback = face.controls.playback;
    if (face.standaloneKeypad) {
        // The standalone test remote consumes the legacy desktop key codes.
        for (auto& key : taps.keypad.keys) {
            if (key == Key::navBack)
                key = Key::back;
            else if (key == Key::navHome)
                key = Key::home;
        }
    } else {
        taps.top = taps.keypad.done;
    }
    if (face.remote != RemoteState::active)
        taps.bottom = face.homeAction(taps.keypad.transport);
    return {drawKeypad, taps};
}
} // namespace puck::ui
