#include "ui/pages.h"
#include "ui/widgets.h"

namespace puck::ui {
namespace {
void drawFavorites(const Paint& p, const Face& face, const TapMap& taps) {
    const auto& layout = face.pages.content().favorites;
    drawRing(p, face.pages.favorites.ring, taps, face);
    p.circle(0, 0, taps.ring.center - 5, p.theme.background.value_or(0x0d171f),
             p.theme.border.value_or(0x273944));
    p.text(layout.heading, layout.title, lv_font_montserrat_20, p.theme.text);
    p.text(0, 0, 220, LV_SYMBOL_LEFT "   " + layout.back, lv_font_montserrat_24, p.theme.accent);
    p.text(layout.notice, face.notice, lv_font_montserrat_16,
           face.warning ? p.theme.warning : p.theme.secondary);
}
} // namespace

Page favoritesPage(const Face& face) {
    const auto& page = face.pages.favorites;
    auto taps = ringTaps(page.ring, face);
    taps.ring = page.regions;
    taps.center = page.center;
    return {drawFavorites, taps};
}
} // namespace puck::ui
