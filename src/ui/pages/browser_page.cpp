#include "ui/pages.h"
#include "ui/widgets.h"

namespace puck::ui {
namespace {
void drawBrowser(const Paint& p, const Face& f, const TapMap& taps) {
    drawListFrame(p, f, f.menu.title, taps.bottom == Key::closeMenu ? "Close" : "Back");
    const auto& list = taps.list;
    for (int i = 0; i < ListWindow::visible; ++i) {
        if (i && f.list.first + i < f.list.count)
            drawDivider(p, list.top() + i * list.height, list.width);
        const auto& row = f.menu.rows[i];
        const int y = list.center(i);
        p.text(-10, y - 10, 286, row.title, p.labelFont(), p.theme.text, LV_TEXT_ALIGN_LEFT);
        p.text(-10, y + 13, 286, row.note, lv_font_montserrat_14, p.theme.secondary, LV_TEXT_ALIGN_LEFT);
        if (taps.rows[i] != Key::none)
            p.text(142, y, 24, LV_SYMBOL_RIGHT, lv_font_montserrat_16, p.theme.accent);
    }
}
} // namespace

Page browserPage(const Face& face) {
    return {drawBrowser, menuTaps(face)};
}
} // namespace puck::ui
