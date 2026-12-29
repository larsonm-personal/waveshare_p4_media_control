#pragma once
#include "ui/touch.h"
#include <cmath>
#include <cstdlib>

// Independent floating-point reference for the integer gesture engine.
// Only layout fixtures and exhaustive pixel tests include this header.
namespace puck::ui {
// Each page starts with no actions. Coordinates are local to the round display.
struct TapMap {
    enum class Layout { ring, tiles, list, whole, keypad };
    Layout layout = Layout::ring;
    RingRegions ring;
    PageBindings::Keypad keypad;
    bool navigation = false, playback = false;
    PlayerKeyFilter playerFilter;
    bool padEnabled(Key key) const {
        const bool chapter = key == Key::previous || key == Key::next;
        return (chapter ? playback : navigation) && playerFilter.allows(key);
    }
    Key center = Key::none;
    Key shortcut = Key::none;
    Rectangle shortcutArea{};
    Key top = Key::none, right = Key::none, bottom = Key::none, left = Key::none;
    ButtonSet tiles{};
    Rectangle upper = topBar, lower = bottomBar;

    // A partially visible first row makes room for part of a fifth row.
    ListGeometry list;
    int offset = 0;
    std::array<Key, ListWindow::visible + 1> rows{};
    Key at(int x, int y) const;
};

inline TapMap menuTaps(const Face& face) {
    TapMap taps;
    taps.layout = TapMap::Layout::list;
    taps.bottom = face.menuBindings().back;
    taps.list = face.listLayout().geometry;
    taps.offset = face.list.pixelOffset(taps.list.height);
    for (int i = 0; i < int(taps.rows.size()); ++i) {
        const auto key = static_cast<Key>(int(Key::row1) + i);
        if (face.selectedRow(key) >= 0)
            taps.rows[i] = key;
    }
    return taps;
}

inline Key TapMap::at(int x, int y) const {
    if (!insideDial(x, y))
        return Key::none;
    x -= radius;
    y -= radius;
    if (shortcut != Key::none && shortcutArea.contains(x, y))
        return shortcut;
    const int r2 = x * x + y * y;
    if (layout == Layout::whole)
        return center;
    if (layout == Layout::keypad) {
        const auto& regions = keypad.regions;
        for (size_t i = 0; i < keypad.keys.size(); ++i) {
            const auto key = keypad.keys[i];
            if (key != Key::none && regions.circles[i].contains(x, y))
                return padEnabled(key) ? key : Key::none;
        }
        if (regions.done.contains(x, y))
            return top;
        if (regions.transport.contains(x, y))
            return bottom;
        return Key::none;
    }
    if (layout == Layout::tiles) {
        // Navigation bars are drawn over the wedges. They own the same pixels on touch.
        if (upper.contains(x, y))
            return top;
        if (lower.contains(x, y))
            return bottom;
    }
    if (layout == Layout::list) {
        if (list.exit.contains(x, y))
            return bottom;
        if (x < -list.width / 2 || x >= list.width / 2 || y < list.top() || y >= list.bottom())
            return Key::none;
        return rows[(y - list.top() + offset) / list.height];
    }
    if (r2 < ring.center * ring.center)
        return center;
    double angle = std::atan2(x, -y) / radiansPerDegree;
    if (angle < 0)
        angle += 360;
    const ButtonSet keys = layout == Layout::tiles ? tiles : ButtonSet{top, right, bottom, left};
    for (size_t i = 0; i < keys.size(); ++i) {
        if (keys[i] == Key::none)
            continue;
        const auto& region = ring.sectors[i];
        if (region.inner * region.inner <= r2 && r2 < region.outer * region.outer && region.covers(angle))
            return keys[i];
    }
    return Key::none;
}
} // namespace puck::ui
