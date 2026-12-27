#include "ui/pages.h"
#include "ui/widgets.h"

namespace puck::ui {
namespace {
void drawPlayer(const Paint& p, const Face& f, const TapMap& taps) {
    drawRing(p, f.pages.home.ring, taps, f);
    const auto& layout = f.pages.content().home;
    drawLevel(p, f, layout, taps.ring.center);
    const bool transport = taps.center != Key::none;
    const bool showPreset = !f.preset.empty() && f.preset != f.source;
    const bool compact = transport && (!f.notice.empty() || showPreset);
    if (transport) {
        const int y = compact ? -11 : -2;
        p.box(-65, y - 19, 130, 38, p.corner(19), p.theme.highlight.value_or(0x143c38));
        const auto action = f.playbackLabel(taps.center);
        if (action == Key::play)
            p.text(0, y, 122, layout.play + " / " + layout.pause, lv_font_montserrat_16, p.theme.accent);
        else
            p.text(0, y, 122,
                   action == Key::pauseOnly ? LV_SYMBOL_PAUSE "   " + layout.pause
                                            : LV_SYMBOL_PLAY "   " + layout.play,
                   p.labelFont(), p.theme.accent);
    }
    // The home fields are anchored to the two-line transport view.
    const int shift = transport ? (compact ? -15 : 0) : -39;
    const bool audio =
        layout.audio.width && (!f.controls.playback || (f.settings.showAudio && !f.audio.empty()));
    const bool video = f.settings.showVideo && !f.video.empty();
    const bool second = layout.video.width && (!f.detail.empty() || video);
    const bool twoLines = audio && second;
    const int first = shift + (transport && !twoLines ? 10 : 0);
    if (audio)
        p.text(layout.audio.shifted(first), f.audio, p.labelFont(), p.theme.text);
    if (second)
        p.text(layout.video.shifted(twoLines ? shift : first - 23), f.detail.empty() ? f.video : f.detail,
               lv_font_montserrat_16, p.theme.secondary);
    if (!f.notice.empty())
        p.text(layout.notice.shifted(compact ? 7 : 0), f.notice, lv_font_montserrat_16,
               f.warning ? p.theme.warning : p.theme.accent);
    else if (showPreset)
        p.text(layout.notice.shifted(compact ? 7 : 0), LV_SYMBOL_LIST "  " + f.preset, lv_font_montserrat_16,
               p.theme.accent);
    drawProgress(p, f, layout);
}
} // namespace

Page playerPage(const Face& face) {
    auto taps = ringTaps(face.pages.home.ring, face);
    taps.ring = face.pages.home.regions;
    if (face.controls.playback)
        taps.center = face.pages.home.center;
    return {drawPlayer, taps};
}
} // namespace puck::ui
