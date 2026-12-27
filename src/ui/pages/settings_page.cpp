#include "ui/pages.h"
#include "ui/widgets.h"
#include <algorithm>

namespace puck::ui {
namespace {
std::string interval(Millis ms) {
    if (ms % 3600000 == 0)
        return std::to_string(ms / 3600000) + " h";
    if (ms % 60000 == 0)
        return std::to_string(ms / 60000) + " min";
    return std::to_string(ms / 1000) + " s";
}

void drawOption(const Paint& p, int y, Key key, const Settings& settings, const SettingsLayout& labels) {
    auto label = [&](const std::string& title) {
        p.text(-65, y, 162, title, p.labelFont(), p.theme.text, LV_TEXT_ALIGN_LEFT);
    };
    auto choice = [&](const std::string& title, const std::string& value) {
        label(title);
        p.text(79, y, 100, value, lv_font_montserrat_16, p.theme.accent, LV_TEXT_ALIGN_RIGHT);
        p.text(145, y, 18, LV_SYMBOL_REFRESH, lv_font_montserrat_14, p.theme.secondary);
    };
    auto toggle = [&](const std::string& title, bool enabled) {
        label(title);
        p.box(92, y - 14, 54, 28, 14, enabled ? p.theme.accent : p.theme.track.value_or(0x354855));
        p.circle(enabled ? 132 : 106, y, 10,
                 enabled ? p.theme.onAccent.value_or(0x0d3431) : p.theme.secondary);
    };
    switch (key) {
    case Key::screenTimeout:
        choice(labels.screen, interval(settings.darkAfter));
        break;
    case Key::sleepTimeout:
        choice(labels.sleep, interval(settings.sleepAfter));
        break;
    case Key::timeDisplay:
        choice(labels.playback, settings.elapsed ? "Elapsed" : "Remaining");
        break;
    case Key::volumeTicks:
        toggle(labels.volume, settings.volumeRing);
        break;
    case Key::audioInfo:
        toggle(labels.audio, settings.showAudio);
        break;
    case Key::videoInfo:
        toggle(labels.video, settings.showVideo);
        break;
    case Key::pairEquipment:
    case Key::networkInfo:
        label(key == Key::networkInfo ? labels.network : labels.pairing);
        p.text(140, y, 24, LV_SYMBOL_RIGHT, lv_font_montserrat_16, p.theme.accent);
        break;
    case Key::shortcuts:
    case Key::switches:
    case Key::remotes:
        label(key == Key::shortcuts ? labels.shortcuts : key == Key::switches ? labels.switches : labels.ir);
        p.text(96, y, 112, labels.browse + "  " LV_SYMBOL_RIGHT, lv_font_montserrat_16, p.theme.accent,
               LV_TEXT_ALIGN_RIGHT);
        break;
    default:
        break;
    }
}

void drawConfirm(const Paint& p, const Face& f, const TapMap&) {
    const auto& geometry = f.listLayout().geometry;
    drawListFrame(p, f, "Restore defaults?", "Cancel");
    const int row = f.settingsList().confirmRow(f.list);
    const int shift = geometry.y + (row == 0 ? geometry.height : 0);
    const bool stock = f.resetStockFiles;
    p.text(0, shift - 100, 304, stock ? "Reset scenes and settings?" : "Reset scenes, buttons,",
           p.labelFont(), p.theme.text);
    p.text(0, shift - 72, 324, stock ? "Replace stock remote files?" : "display and timing?", p.labelFont(),
           p.theme.text);
    p.text(0, shift - 26, 344,
           stock ? "Pairings and private remotes stay." : "Device connections stay saved.",
           lv_font_montserrat_16, p.theme.secondary);
    const int y = geometry.center(row);
    p.box(-146, y - 24, 292, 48, p.corner(14), 0x392427, 0x894839);
    p.text(0, y, 280, LV_SYMBOL_REFRESH "   Restore defaults", p.labelFont(), p.theme.warning);
}

void drawSave(const Paint& p, int y, DisplaySave state, const std::string& title) {
    if (state == DisplaySave::saved) {
        p.text(0, y, 280, LV_SYMBOL_OK "   Display saved", p.labelFont(), p.theme.accent);
        return;
    }
    const bool failed = state == DisplaySave::failed;
    p.box(-146, y - 22, 292, 44, p.corner(14), failed ? 0x392427 : p.theme.highlight.value_or(0x102c2d),
          failed ? 0x894839 : p.theme.border.value_or(0x37716b));
    p.text(0, y, 278, failed ? LV_SYMBOL_REFRESH "   Save failed. Retry" : LV_SYMBOL_SAVE "   " + title,
           p.labelFont(), failed ? p.theme.warning : p.theme.accent);
}

void drawSetting(const Paint& p, const Face& f, int i, int y) {
    const auto key = f.settingsList().rows[i];
    const auto& labels = f.pages.content().settings;
    if (key == Key::restoreDefaults)
        p.text(0, y, 285, f.restore == Restore::failed ? "Reset failed. Retry" : labels.restore,
               p.labelFont(), p.theme.warning);
    else if (key == Key::saveDisplay)
        drawSave(p, y, f.displaySave, labels.save);
    else
        drawOption(p, y, key, f.settings, labels);
}

void drawSettings(const Paint& p, const Face& f, const TapMap& taps) {
    drawListFrame(p, f, "Settings",
                  taps.bottom == Key::home       ? "Home"
                  : taps.bottom == Key::pageBack ? "Back"
                                                 : "Scenes");
    drawListRows(p, f, drawSetting);
}
} // namespace

Page settingsPage(const Face& face) {
    TapMap taps;
    taps.layout = TapMap::Layout::list;
    taps.list = face.listLayout().geometry;
    const auto settings = face.settingsList();
    if (face.restore == Restore::confirm) {
        taps.bottom = Key::cancelDefaults;
        taps.rows[settings.confirmRow(face.list)] = Key::confirmDefaults;
        return {drawConfirm, taps};
    }
    const auto& page = face.pages.settings;
    taps.bottom = face.observerSettings ? Key::home : page.bottom;
    taps.offset = face.list.pixelOffset(taps.list.height);
    for (int i = 0; i < int(taps.rows.size()) && face.list.first + i < settings.count; ++i) {
        const auto key = settings.rows[face.list.first + i];
        if (key != Key::saveDisplay || face.displaySave != DisplaySave::saved)
            taps.rows[i] = key;
    }
    return {drawSettings, taps};
}
} // namespace puck::ui
