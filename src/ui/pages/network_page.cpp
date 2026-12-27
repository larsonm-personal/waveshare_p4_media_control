#include "ui/pages.h"
#include "ui/widgets.h"
#include "puck_build_info.h"

namespace puck::ui {
namespace {
// Four bars share one baseline. Only the station supplies the quality reading.
void drawSignal(const Paint& p, const Readout& slot, int bars) {
    if (!slot.width || bars < 0)
        return;
    const auto dim = p.theme.track.value_or(0x425864);
    constexpr int gap = 2;
    const int step = (slot.width + gap) / 4;
    const int left = slot.x - (4 * step - gap) / 2;
    for (int i = 0; i < 4; ++i) {
        const int height = 6 + 4 * i;
        p.box(left + step * i, slot.y + 9 - height, step - gap, height, 1, i < bars ? p.theme.accent : dim);
    }
}

void drawNetwork(const Paint& p, const Face& face, const TapMap& taps) {
    const auto& info = *face.network;
    const auto& layout = face.pages.content().network;
    const auto& theme = p.theme;
    p.circle(0, 0, 227, theme.background.value_or(0x0d171f), theme.border.value_or(0x273944));
    p.text(layout.heading, layout.title, lv_font_montserrat_24, theme.accent);
    p.text(layout.wifi, layout.wireless, lv_font_montserrat_16, theme.secondary);
    drawSignal(p, layout.signal, info.bars);
    // A local dial can open before its first station sample arrives.
    if (info.ssid.empty() && info.hint.empty()) {
        p.text(layout.checking, layout.waiting, lv_font_montserrat_20, theme.text);
    } else {
        p.text(layout.ssid, info.ssid.empty() ? layout.disconnected : info.ssid, lv_font_montserrat_20,
               theme.text);
        p.text(layout.ip, info.ip.empty() ? layout.no_address : layout.address + "  " + info.ip,
               lv_font_montserrat_20, theme.text);
    }
    drawDivider(p, layout.top_rule);
    if (!info.hint.empty()) {
        p.text(layout.off, layout.disabled, lv_font_montserrat_20, theme.secondary);
        p.text(layout.hint, info.hint, lv_font_montserrat_16, theme.text);
    } else if (!info.webmin.empty()) {
        p.text(layout.instructions, layout.open, lv_font_montserrat_16, theme.secondary);
        p.text(layout.webmin, info.webmin, lv_font_montserrat_20, theme.accent);
        p.text(layout.login, layout.sign_in, lv_font_montserrat_16, theme.text);
    }
    drawDivider(p, layout.bottom_rule);
    p.text(layout.build, buildSummary, lv_font_montserrat_16, theme.secondary);
    drawNav(p, taps.shortcutArea, (LV_SYMBOL_LEFT "   " + layout.back).c_str());
}
} // namespace

Page networkPage(const Face& face) {
    TapMap taps;
    taps.shortcutArea = face.pages.network.bar;
    taps.shortcut = face.pages.network.back;
    return {drawNetwork, taps};
}
} // namespace puck::ui
