#include "ui/pages.h"
#include "ui/widgets.h"

namespace puck::ui {
namespace {
void drawRemote(const Paint& p, const Face& f, const TapMap& taps) {
    const bool active = f.remote == RemoteState::active;
    p.circle(0, 0, 227, p.theme.background.value_or(0x0d171f), p.theme.border.value_or(0x273944));
    const auto& top = taps.ring.sectors[0];
    const auto& bottom = taps.ring.sectors[2];
    auto caption = [&](const Sector& s, const char* text) {
        p.arc(0, 0, s.edge(), s.thickness(), s.arcStart(), s.arcEnd(), p.theme.highlight.value_or(0x102c2d));
        const auto [x, y] = s.label();
        p.text(x, y, 182, text, p.labelFont(), p.theme.accent);
    };
    if (taps.top == Key::controlShield)
        caption(top, "Control Shield");
    else if (!f.controls.navigation) {
        const auto [x, y] = top.label();
        p.text(x, y, 228, LV_SYMBOL_WIFI "   No receiver", lv_font_montserrat_16, p.theme.warning);
    }
    if (active) {
        const auto& remote = f.pages.remote;
        drawRing(p, {Key::none, remote.right, Key::none, remote.left}, taps, f);
    }
    p.circle(0, 0, taps.ring.center, p.theme.background.value_or(0x0a1118),
             active ? p.theme.accent : p.theme.border.value_or(0x314755));
    const auto& layout = f.pages.content().remote;
    p.text(layout.heading, LV_SYMBOL_BLUETOOTH "  " + layout.title, lv_font_montserrat_16, p.theme.accent);
    p.text(layout.source, f.source, lv_font_montserrat_32, p.theme.text);

    const bool connected = active || f.remote == RemoteState::ready;
    const std::string label = active      ? LV_SYMBOL_PLAY " " LV_SYMBOL_PAUSE "   Play / Pause"
                              : connected ? "Control " + f.source
                              : f.remote == RemoteState::saved ? "Connect " + f.source
                                                               : "Pair a device";
    const bool blocked = taps.center == Key::none;
    const Ink fill = blocked  ? p.theme.button.value_or(0x182d36)
                     : active ? p.theme.accent
                              : p.theme.highlight.value_or(0x16423c);
    const Ink text = blocked  ? p.theme.secondary
                     : active ? p.theme.onAccent.value_or(0x0a211e)
                              : p.theme.accent;
    if (!active || f.pages.remote.active != Key::none) {
        p.box(-108, -2, 216, 46, p.corner(23), fill);
        p.text(0, 21, 202, label, p.labelFont(), text);
    }
    p.text(layout.notice, f.notice.empty() ? f.detail : f.notice, lv_font_montserrat_14,
           f.notice.empty() ? p.theme.secondary : p.theme.accent);
    caption(bottom, active ? LV_SYMBOL_LEFT "   Exit remote" : LV_SYMBOL_SETTINGS "   Devices");
}
} // namespace

Page remotePage(const Face& face) {
    TapMap taps;
    const auto& page = face.pages.remote;
    taps.ring = page.regions;
    taps.bottom = page.bottom;
    if (face.controls.navigation)
        taps.top = page.top;
    switch (face.remote) {
    case RemoteState::unpaired:
        taps.center = page.unpaired;
        break;
    case RemoteState::saved:
        taps.center = page.saved;
        break;
    case RemoteState::ready:
        taps.center = page.ready;
        break;
    case RemoteState::active:
        taps.bottom = page.exit;
        if (face.controls.playback) {
            taps.left = page.left;
            taps.right = page.right;
            taps.center = page.active;
        }
        break;
    }
    return {drawRemote, taps};
}
} // namespace puck::ui
