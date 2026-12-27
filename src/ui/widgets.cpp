#include "widgets.h"
#include <algorithm>
#include <cmath>

namespace puck::ui {
TapMap ringTaps(const ButtonSet& buttons, const Face& face) {
    const auto& [top, right, bottom, left] = buttons;
    TapMap taps;
    taps.top = face.homeAction(top);
    taps.right = face.homeAction(right);
    taps.bottom = face.homeAction(bottom);
    taps.left = face.homeAction(left);
    return taps;
}

namespace {
void sector(const Paint& p, const Sector& region, Key key, Key active, const Face& f) {
    constexpr Ink disabled = 0x586b79;
    const bool enabled = active != Key::none;
    if (key == Key::none)
        return;
    const bool isMuted = key == Key::mute && f.muted;
    const bool accent = active == Key::scenes;
    const Ink bg = isMuted  ? 0x462624
                   : accent ? p.theme.highlight.value_or(0x133332)
                            : p.theme.button.value_or(0x18232d);
    p.arc(0, 0, region.edge(), region.thickness(), region.arcStart(), region.arcEnd(), bg);
    const auto [x, y] = region.label();
    const Ink ink = enabled ? p.theme.text : disabled;
    // Leave space for the optional Full remote launcher on the top sector.
    const auto& home = f.pages.home;
    const bool alongside = f.view == View::home && x == 0 && y < 0 && f.hasHandsets() &&
                           home.fullRemote != Key::none && home.remoteButton.y < -100;
    const int offset = alongside ? (home.remoteButton.x > 0 ? -46 : 46) : 0;
    switch (key) {
    case Key::mute:
        p.text(x + offset, y, 100, f.muted ? LV_SYMBOL_MUTE : LV_SYMBOL_VOLUME_MAX, lv_font_montserrat_32,
               f.muted ? p.theme.warning : ink);
        break;
    case Key::favorites:
        if (x == 0)
            p.text(x + offset, y, 118, "Favorites", lv_font_montserrat_20, p.theme.accent);
        else
            p.text(x, y, 76, "Favorites", lv_font_montserrat_14, p.theme.accent);
        break;
    case Key::scenes:
        if (x == 0)
            p.text(x, y, 160, LV_SYMBOL_LIST "  Scenes", lv_font_montserrat_20, p.theme.accent);
        else {
            p.text(x, y - 12, 68, LV_SYMBOL_LIST, lv_font_montserrat_22, p.theme.accent);
            p.text(x, y + 14, 68, "Scenes", lv_font_montserrat_14, p.theme.accent);
        }
        break;
    case Key::navHome:
    case Key::navBack:
        p.text(x, y - 11, 68, "Player", lv_font_montserrat_14, ink);
        p.text(x, y + 11, 68, key == Key::navHome ? "Home" : "Back", lv_font_montserrat_14, ink);
        break;
    case Key::playerKeypad:
        if (x == 0)
            p.text(x, y, 164, "Player keypad", lv_font_montserrat_20, ink);
        else {
            p.text(x, y - 11, 68, "Player", lv_font_montserrat_14, ink);
            p.text(x, y + 11, 68, "keypad", lv_font_montserrat_14, ink);
        }
        break;
    case Key::settings:
        p.text(x, y, 68, LV_SYMBOL_SETTINGS, lv_font_montserrat_28, ink);
        break;
    case Key::playOnly:
    case Key::pauseOnly:
    case Key::play: {
        const auto action = f.playbackLabel(key);
        const char* icon = action == Key::play        ? LV_SYMBOL_PLAY " " LV_SYMBOL_PAUSE
                           : action == Key::pauseOnly ? LV_SYMBOL_PAUSE
                                                      : LV_SYMBOL_PLAY;
        p.text(x, y, 68, icon, lv_font_montserrat_28, ink);
        break;
    }
    case Key::scene1:
    case Key::scene2:
    case Key::scene3:
    case Key::scene4:
        if (enabled) {
            const auto& tile = f.sceneTiles[sceneSlot(key)];
            p.text(x, y - 12, 68, LV_SYMBOL_LIST, lv_font_montserrat_20, p.theme.accent);
            p.text(x, y + 14, x == 0 ? 164 : 68, tile.label, lv_font_montserrat_14, p.theme.text);
        }
        break;
    case Key::equipmentTop:
    case Key::equipmentRight:
    case Key::equipmentBottom:
    case Key::equipmentLeft:
        if (const auto reason = f.equipmentBlock[equipmentSlot(key)])
            p.text(x, y - 11, 82, reason, lv_font_montserrat_14, ink);
        else
            p.text(x, y - 11, 68, LV_SYMBOL_SETTINGS, lv_font_montserrat_16, ink);
        p.text(x, y + 12, x == 0 ? 164 : 68, f.activeRing().labels[equipmentSlot(key)], lv_font_montserrat_14,
               ink);
        break;
    case Key::irTop:
    case Key::irRight:
    case Key::irBottom:
    case Key::irLeft:
        if (enabled) {
            p.text(x, y - 12, 68, "IR", lv_font_montserrat_16, p.theme.accent);
            p.text(x, y + 12, x == 0 ? 164 : 68, f.activeRing().labels[irSlot(key)], lv_font_montserrat_14,
                   p.theme.text);
        }
        break;
    case Key::previous:
        p.text(x, y, 68, LV_SYMBOL_PREV, lv_font_montserrat_28, ink);
        break;
    case Key::next:
        p.text(x, y, 68, LV_SYMBOL_NEXT, lv_font_montserrat_28, ink);
        break;
    case Key::screenOff:
        if (x == 0)
            p.text(x, y, 172, "Screen off", lv_font_montserrat_20, p.theme.accent);
        else {
            p.text(x, y - 11, 76, "Screen", lv_font_montserrat_16, p.theme.accent);
            p.text(x, y + 11, 76, "off", lv_font_montserrat_16, p.theme.accent);
        }
        break;
    case Key::quieter:
        p.text(x, y, 68, LV_SYMBOL_MINUS, lv_font_montserrat_28, ink);
        break;
    case Key::louder:
        p.text(x, y, 68, LV_SYMBOL_PLUS, lv_font_montserrat_28, ink);
        break;
    default:
        break;
    }
}
} // namespace

void drawRing(const Paint& p, const ButtonSet& buttons, const TapMap& taps, const Face& face) {
    const ButtonSet active{taps.top, taps.right, taps.bottom, taps.left};
    for (size_t i = 0; i < buttons.size(); ++i)
        sector(p, taps.ring.sectors[i], buttons[i], active[i], face);
}

namespace {
void meter(const Paint& p, int level, bool muted) {
    const int ticks = std::clamp(level, 0, 100) * 60 / 100;
    for (int i = 0; i < 60; ++i) {
        int angle = (122 + 5 * i) % 360;
        p.arc(0, 0, 227, (i % 5 == 0 ? 11 : 8), angle, (angle + 3) % 360,
              i < ticks ? (muted ? p.theme.warning : p.theme.accent) : p.theme.track.value_or(0x30414a));
    }
}
} // namespace

void drawNav(const Paint& p, const Rectangle& bar, const char* text) {
    p.box(bar.x - bar.width / 2, bar.y - bar.height / 2, bar.width, bar.height, p.corner(bar.height / 2),
          p.theme.highlight.value_or(0x102c2d), p.theme.border.value_or(0x37716b));
    p.text(bar.x, bar.y, bar.width - 12, text, p.labelFont(), p.theme.accent);
}

void drawListFrame(const Paint& p, const Face& face, const std::string& title, const std::string& back) {
    p.circle(0, 0, 227, p.theme.background.value_or(0x0d171f), p.theme.border.value_or(0x273944));
    const auto& layout = face.listLayout();
    const auto& list = face.list;
    const bool confirm = face.restore == Restore::confirm;
    const auto& heading = confirm || layout.title.empty() ? title : layout.title;
    const auto& exit = confirm || layout.exitLabel.empty() ? back : layout.exitLabel;
    const std::string icon = face.view == View::settings && !confirm ? LV_SYMBOL_SETTINGS "   " : "";
    p.text(0, -175, 246, icon + heading, lv_font_montserrat_24, p.theme.accent);
    if (!confirm && list.last() > 0) {
        const int track = 4 * layout.geometry.height - 36;
        const int thumb = std::max(10, track * ListWindow::visible / list.count);
        const int top = layout.geometry.y - track / 2 + (track - thumb) * list.position() / list.limit();
        p.box(178, layout.geometry.y - track / 2, 5, track, 2, p.theme.track.value_or(0x2c414c));
        if (p.drawing)
            p.drawing->thumb(p.x + 178, p.y + top, 5, thumb, track - thumb, p.theme.accent);
        else
            p.box(178, top, 5, thumb, 2, p.theme.accent);
    }
    drawNav(p, layout.geometry.exit, (LV_SYMBOL_LEFT "   " + exit).c_str());
}

void drawListRows(const Paint& p, const Face& face, DrawRow row) {
    const auto& g = face.listLayout().geometry;
    const int position = face.list.pixelPosition(g.height);
    auto drawRows = [&](int first, int end) {
        for (int i = first; i < end; ++i) {
            const int top = g.top() + i * g.height - position;
            if (i && top != g.top())
                drawDivider(p, top, g.width);
            row(p, face, i, top + g.height / 2);
        }
    };
    // Webmin gets the short list once so it can track a finger without a round trip per pixel.
    if (p.drawing) {
        p.drawing->list(p.x - g.width / 2, p.y + g.top(), g.width, g.bottom() - g.top(), position,
                        face.list.last() * g.height);
        drawRows(0, face.list.count);
        return;
    }

    // LVGL saves the current clip on each draw task. Keep the title and Back button fixed.
    const lv_area_t saved = p.layer->_clip_area;
    const int top = std::max<int>(saved.y1, p.y + g.top());
    const int bottom = std::min<int>(saved.y2, p.y + g.bottom() - 1);
    if (top > bottom)
        return;
    p.layer->_clip_area.y1 = top;
    p.layer->_clip_area.y2 = bottom;
    const int end = face.list.first + ListWindow::visible + (face.list.offset != 0);
    drawRows(face.list.first, std::min(end, face.list.count));
    p.layer->_clip_area = saved;
}

void drawDivider(const Paint& p, const Readout& slot) {
    if (slot.width)
        p.box(slot.x - slot.width / 2, slot.y, slot.width, 1, 0, p.theme.border.value_or(0x2b3b46));
}

void drawLevel(const Paint& p, const Face& face, const LevelLayout& layout, int center) {
    p.circle(0, 0, center, p.theme.background.value_or(0x090f14), p.theme.border.value_or(0x23333e));
    if (face.settings.volumeRing)
        meter(p, face.level, face.muted);
    p.text(layout.source, face.source, p.labelFont(), p.theme.accent, LV_TEXT_ALIGN_CENTER, 1);
    const auto [x, y, width] = layout.volume;
    if (!width)
        return;
    if (face.muted) {
        p.text(x, y, width + 50, layout.muted, lv_font_montserrat_36, p.theme.warning);
    } else {
        lv_point_t size;
        const auto& font = p.readoutFont();
        lv_text_get_size(&size, face.volume.c_str(), &font, 0, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
        p.text(x - (face.units.empty() ? 0 : 16), y, width, face.volume, font, p.theme.text);
        p.text(x + size.x / 2 + 10, y + 8, 50, face.units, p.labelFont(), p.theme.secondary);
    }
}

void drawProgress(const Paint& p, const Face& face, const ProgressLayout& layout) {
    if (face.progress < 0)
        return;
    const auto [x, y, width] = layout.progress;
    if (width) {
        const int height = p.theme.progressHeight;
        const int top = y - height / 2;
        p.box(x - width / 2, top, width, height, height / 2, p.theme.track.value_or(0x30414a));
        if (face.progress > 0)
            p.box(x - width / 2, top, std::max(2, width * face.progress / 100), height, height / 2,
                  p.theme.accent);
    }
    p.text(layout.percent, std::to_string(face.progress) + "%", lv_font_montserrat_16, p.theme.accent,
           LV_TEXT_ALIGN_LEFT);
    p.text(layout.time, face.time, lv_font_montserrat_16, p.theme.text, LV_TEXT_ALIGN_RIGHT);
}

void drawReadout(const Paint& p, const Face& face, const ReceiverLayout& layout, int center) {
    drawLevel(p, face, layout, center);
    p.text(layout.audio, face.audio, lv_font_montserrat_20, p.theme.text);
    p.text(layout.detail, face.detail, lv_font_montserrat_16, p.theme.secondary);
    if (!face.notice.empty())
        p.text(layout.notice, face.notice, lv_font_montserrat_16,
               face.warning ? p.theme.warning : p.theme.accent);
    else if (face.settings.showVideo && !face.video.empty())
        p.text(layout.video, face.video, lv_font_montserrat_16, p.theme.text);
    if (face.progress >= 0) {
        drawProgress(p, face, layout);
        return;
    }
    const auto [x, y, width] = layout.badge;
    if (width) {
        p.box(x - width / 2 - 5, y - 17, width + 10, 34, p.corner(17), p.theme.button.value_or(0x1b2a33));
        p.text(layout.badge, layout.status, lv_font_montserrat_14, p.theme.text);
    }
}
} // namespace puck::ui
