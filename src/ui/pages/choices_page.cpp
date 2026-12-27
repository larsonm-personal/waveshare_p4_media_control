#include "ui/pages.h"
#include "ui/widgets.h"

namespace puck::ui {
namespace {
void drawChoice(const Paint& p, const Face& face, int index, int y) {
    const auto& list = face.choices;
    if (index == list.cursor)
        p.box(-155, y - 26, 310, 52, p.corner(12), p.theme.highlight.value_or(0x102c2d), p.theme.accent);
    const auto& row = list.rows[index];
    if (face.view != View::choices) {
        const auto& note = row.note;
        p.text(0, y - (note.empty() ? 0 : 11), 292, row.title, p.labelFont(), p.theme.text);
        if (!note.empty())
            p.text(0, y + 12, 292, note, lv_font_montserrat_16, p.theme.accent);
        return;
    }
    const bool current = index == list.current;
    p.text(-47, y, 202, row.title, p.labelFont(), current ? p.theme.accent : p.theme.text,
           LV_TEXT_ALIGN_LEFT);
    if (current)
        p.text(101, y, 94, "Current", lv_font_montserrat_16, p.theme.accent, LV_TEXT_ALIGN_RIGHT);
}

void drawChoices(const Paint& p, const Face& face, const TapMap& taps) {
    drawListFrame(p, face, face.choices.title, taps.bottom == Key::closeMenu ? "Close" : face.choices.back);
    drawListRows(p, face, drawChoice);
}
} // namespace

Page choicesPage(const Face& face) {
    return {drawChoices, menuTaps(face)};
}
} // namespace puck::ui
