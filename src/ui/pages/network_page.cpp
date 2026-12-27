#include "ui/pages.h"
#include "ui/widgets.h"
#include "puck_build_info.h"

namespace puck::ui {
namespace {
void drawWifi(const Paint& p, int bars) {
    constexpr int y = -126;
    p.text(bars < 0 ? 0 : -19, y, 52, "Wi-Fi", lv_font_montserrat_16, p.theme.secondary);
    if (bars < 0)
        return;

    const auto dim = p.theme.track.value_or(0x425864);
    for (int i = 0; i < 4; ++i) {
        const int height = 6 + 4 * i;
        p.box(12 + 7 * i, y + 9 - height, 5, height, 1, i < bars ? p.theme.accent : dim);
    }
}

void drawNetwork(const Paint& p, const Face& face, const TapMap& taps) {
    const auto& info = *face.network;
    const auto& theme = p.theme;
    p.circle(0, 0, 227, theme.background.value_or(0x0d171f), theme.border.value_or(0x273944));
    p.text(0, -172, 248, face.pages.content().settings.network, lv_font_montserrat_24, theme.accent);
    drawWifi(p, info.bars);
    // A local dial can open before its first station sample arrives.
    const bool checking = info.ssid.empty() && info.hint.empty();
    if (checking) {
        p.text(0, -80, 380, "Checking connection...", lv_font_montserrat_20, theme.text);
    } else {
        p.text(0, -97, 380, info.ssid.empty() ? "Disconnected" : info.ssid, lv_font_montserrat_20,
               theme.text);
        p.text(0, -62, 374, info.ip.empty() ? "No IP address" : "IP  " + info.ip, lv_font_montserrat_20,
               theme.text);
    }
    drawDivider(p, -34, 328);
    if (!info.hint.empty()) {
        p.text(0, 0, 360, "Webmin is off", lv_font_montserrat_20, theme.secondary);
        p.text(0, 34, 400, info.hint, lv_font_montserrat_16, theme.text);
    } else if (!info.webmin.empty()) {
        p.text(0, -6, 386, "Open Webmin on the same Wi-Fi", lv_font_montserrat_16, theme.secondary);
        p.text(0, 26, 410, info.webmin, lv_font_montserrat_20, theme.accent);
        p.text(0, 56, 384, "Sign in with your Webmin password", lv_font_montserrat_16, theme.text);
    }
    drawDivider(p, 85, 294);
    p.text(0, 114, 346, buildSummary, lv_font_montserrat_16, theme.secondary);
    drawNav(p, taps.lower, LV_SYMBOL_LEFT "   Back");
}
} // namespace

Page networkPage(const Face& face) {
    TapMap taps;
    taps.layout = TapMap::Layout::tiles;
    taps.lower = face.pages.content().settings.geometry.exit;
    taps.bottom = Key::pageBack;
    return {drawNetwork, taps};
}
} // namespace puck::ui
