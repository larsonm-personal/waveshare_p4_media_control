#include "ui/pages.h"
#include "ui/widgets.h"

namespace puck::ui {
namespace {
void drawObserver(const Paint& p, const Face& f, const TapMap& taps) {
    p.arc(0, 0, 212, 65, 0, 360, p.theme.button.value_or(0x101a21));
    const auto& layout = f.pages.content().observer;
    const bool showFormat = layout.format.width && !f.mediaFormat.empty();
    const bool formatAbove = taps.bottom == Key::settings && layout.header.width && !f.mediaFormat.empty();
    const auto mode = f.progress >= 0 ? LV_SYMBOL_EYE_OPEN "  " + layout.status : LV_SYMBOL_EYE_OPEN;
    p.text(layout.observer.shifted(formatAbove ? -9 : 0), f.observer, lv_font_montserrat_14,
           p.theme.secondary, LV_TEXT_ALIGN_CENTER, 2);
    if (formatAbove)
        p.text(layout.header, f.mediaFormat, lv_font_montserrat_16, p.theme.text);
    if (taps.bottom == Key::settings)
        drawNav(p, taps.lower, LV_SYMBOL_SETTINGS "   Settings");
    else if (showFormat) {
        p.text(layout.format, f.mediaFormat, lv_font_montserrat_16, p.theme.text);
        auto badge = layout.mode.shifted(12);
        badge.width = std::max(0, badge.width - 20);
        p.text(badge, mode, lv_font_montserrat_14, p.theme.accent);
    } else if (f.progress >= 0)
        p.text(layout.mode, mode, lv_font_montserrat_16, p.theme.accent);
    else
        p.text(layout.mode, mode, lv_font_montserrat_24, p.theme.accent);
    drawReadout(p, f, layout);
}
} // namespace

Page observerPage(const Face& face) {
    TapMap taps;
    if (face.observerSettings) {
        taps.layout = TapMap::Layout::tiles;
        taps.lower = face.pages.observer.bar;
        taps.bottom = face.pages.observer.bottom;
    }
    return {drawObserver, taps};
}
} // namespace puck::ui
