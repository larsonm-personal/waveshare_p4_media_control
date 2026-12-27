#include "ui/pages.h"

namespace puck::ui {
namespace {
void drawPlayback(const Paint& p, const Face& f, const TapMap&) {
    const auto& layout = f.pages.content().playback;
    p.circle(0, 0, 227, p.theme.background.value_or(0x0d171f), p.theme.border.value_or(0x273944));
    p.arc(0, 0, 214, 10, 132, 48, p.theme.track.value_or(0x283946));
    if (f.progress > 0)
        p.arc(0, 0, 214, 10, 132, (132 + 276 * f.progress / 100) % 360, p.theme.accent);
    p.text(layout.observer, f.observer, lv_font_montserrat_14, p.theme.secondary, LV_TEXT_ALIGN_CENTER, 2);
    p.text(layout.source, f.source, lv_font_montserrat_22, f.warning ? p.theme.warning : p.theme.accent);
    const std::string center = f.progress >= 0    ? std::to_string(f.progress) + "%"
                               : f.notice.empty() ? layout.unavailable
                                                  : f.notice;
    p.text(layout.percent, center, p.readoutFont(), p.theme.text);
    if (f.progress >= 0)
        p.text(layout.time, f.time, lv_font_montserrat_20, p.theme.accent);
    p.text(layout.detail, f.detail, lv_font_montserrat_20, p.theme.text);
    p.text(layout.audio, f.audio, lv_font_montserrat_16, p.theme.secondary);
    p.text(layout.video, f.video, lv_font_montserrat_16, p.theme.secondary);
    p.text(layout.badge, LV_SYMBOL_EYE_OPEN "  " + layout.status, lv_font_montserrat_16, p.theme.secondary);
}
} // namespace

Page playbackPage() {
    return {drawPlayback, {}};
}
} // namespace puck::ui
