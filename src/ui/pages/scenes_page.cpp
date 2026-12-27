#include "ui/pages.h"
#include "ui/widgets.h"

namespace puck::ui {
namespace {
struct Icon {
    const char* symbol{};
    Ink color;
};

Icon iconFor(Scene player, const Theme& theme) {
    switch (player) {
    case Scene::disc:
        return {LV_SYMBOL_VIDEO, 0x8fc9ff};
    case Scene::shield:
        return {LV_SYMBOL_PLAY, theme.accent};
    case Scene::roku:
        return {LV_SYMBOL_IMAGE, 0xd1b0ff};
    case Scene::phone:
        return {LV_SYMBOL_BLUETOOTH, 0xffc886};
    default:
        return {LV_SYMBOL_LIST, theme.secondary};
    }
}

void drawTile(const Paint& p, const Face& f, Key key, const Sector& region) {
    if (key == Key::none)
        return;
    const auto& tile = f.sceneTiles[sceneSlot(key)];
    const auto icon = iconFor(tile.icon, p.theme);
    const Ink fill = tile.selected ? p.theme.highlight.value_or(0x20373e) : p.theme.button.value_or(0x16212b);
    const int edge = region.tileEdge();
    p.arc(0, 0, edge, edge - region.inner - 4, region.arcStart(), region.arcEnd(), fill);
    p.arc(0, 0, edge, 4, region.arcStart(), region.arcEnd(), icon.color);
    const auto [x, y] = region.tileLabel();
    p.text(x, y - 18, 90, icon.symbol, lv_font_montserrat_36, icon.color);
    p.text(x, y + 28, 130, tile.label, p.sceneFont(), p.theme.text);
    if (tile.selected)
        p.text(x + 40, y - 18, 32, LV_SYMBOL_OK, lv_font_montserrat_16, icon.color);
}

void drawScenes(const Paint& p, const Face& f, const TapMap& taps) {
    for (size_t i = 0; i < taps.tiles.size(); ++i)
        drawTile(p, f, taps.tiles[i], taps.ring.sectors[i]);

    auto caption = [](Key key) {
        return key == Key::home ? LV_SYMBOL_HOME "   Home" : LV_SYMBOL_SETTINGS "   Settings";
    };
    drawNav(p, taps.upper, caption(taps.top));
    drawNav(p, taps.lower, caption(taps.bottom));
    const bool on = taps.center == Key::off;
    p.circle(0, 0, taps.ring.center, p.theme.background.value_or(0x0b1117),
             p.theme.border.value_or(0x293743));
    const bool cancel = taps.center == Key::cancelScene;
    if (cancel || taps.center == Key::retryOff) {
        p.text(0, -31, 121, f.notice, p.labelFont(), p.theme.text);
        p.text(0, -6, 128, f.detail, lv_font_montserrat_16, p.theme.warning);
        p.box(-57, 13, 114, 36, p.corner(18), p.theme.highlight.value_or(0x143c38));
        p.text(0, 31, 108, cancel ? "Cancel" : LV_SYMBOL_REFRESH "  Retry off", lv_font_montserrat_16,
               p.theme.accent);
        return;
    }
    if (!on && !f.notice.empty()) {
        const Ink ink = f.warning ? p.theme.warning : p.theme.accent;
        p.text(0, -30, 80, f.warning ? LV_SYMBOL_WARNING : LV_SYMBOL_REFRESH, lv_font_montserrat_22, ink);
        p.text(0, 3, 132, f.notice, p.labelFont(), p.theme.text);
        p.text(0, 29, 118, f.detail, lv_font_montserrat_16, ink);
        return;
    }
    p.text(0, -17, 80, on ? LV_SYMBOL_POWER : LV_SYMBOL_LIST, lv_font_montserrat_28,
           on ? p.theme.warning : p.theme.accent);
    p.text(0, 21, 120, on ? "All off" : "Scenes", p.labelFont(), p.theme.text);
}
} // namespace

Page scenesPage(const Face& face) {
    TapMap taps;
    taps.layout = TapMap::Layout::tiles;
    const auto& page = face.pages.scenes;
    taps.ring = page.regions;
    taps.upper = page.topBar;
    taps.lower = page.bottomBar;
    taps.top = page.top;
    taps.bottom = page.bottom;
    if (face.scenePending)
        taps.center = page.cancel;
    else if (page.center == Key::off) {
        if (face.canRetryOff)
            taps.center = page.retry;
        else if (face.canTurnOff)
            taps.center = page.center;
    }
    for (size_t i = 0; i < taps.tiles.size(); ++i)
        taps.tiles[i] = face.sceneAction(page.tiles[i]);
    return {drawScenes, taps};
}
} // namespace puck::ui
