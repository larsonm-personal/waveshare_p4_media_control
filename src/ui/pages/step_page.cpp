#include "ui/pages.h"
#include "ui/widgets.h"

namespace puck::ui {
namespace {
void drawStep(const Paint& p, const Face& f, const TapMap& taps) {
    const bool armed = f.controls.volume;
    const auto& top = taps.ring.sectors[0];
    const auto& bottom = taps.ring.sectors[2];
    auto paint = [&](const Sector& s, Ink color) {
        p.arc(0, 0, s.edge(), s.thickness(), s.arcStart(), s.arcEnd(), color);
    };
    const auto a = top.label();
    const auto b = bottom.label();
    paint(bottom, armed ? 0x462624 : p.theme.button.value_or(0x121e28));
    if (taps.top == Key::none) {
        p.text(a.x, a.y, 208, "ONE STEP", lv_font_montserrat_16, p.theme.secondary, LV_TEXT_ALIGN_CENTER, 2);
    } else {
        paint(top, 0x163739);
        p.text(a.x, a.y, 200, armed ? "Cancel" : "Arm one step", lv_font_montserrat_20, p.theme.accent);
    }
    const auto& layout = f.pages.content().step;
    drawLevel(p, f, layout, taps.ring.center);
    p.text(layout.audio, f.audio, lv_font_montserrat_22,
           armed || f.warning ? p.theme.warning : p.theme.accent);
    p.text(layout.detail, f.detail, p.labelFont(), p.theme.text);
    p.text(layout.zone, layout.status, lv_font_montserrat_16, p.theme.secondary);
    p.text(b.x, b.y, 178, armed ? LV_SYMBOL_MINUS "  0.5 dB" : "Locked", lv_font_montserrat_20,
           armed ? p.theme.text : p.theme.secondary);
}
} // namespace

Page stepPage(const Face& face) {
    TapMap taps;
    const auto& page = face.pages.step;
    taps.ring = page.regions;
    // Only the trial controller can offer arming or permit a single step.
    if (face.stepAction == Key::armStep)
        taps.top = page.arm;
    if (face.stepAction == Key::cancelStep)
        taps.top = page.cancel;
    if (face.controls.volume)
        taps.bottom = page.bottom;
    return {drawStep, taps};
}
} // namespace puck::ui
