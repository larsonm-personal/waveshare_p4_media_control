#include "touch.h"
#include "keypad.h"
#include <cstdlib>
#include <cmath>

namespace puck::ui {
bool insideDial(int x, int y) {
    if (x < 0 || y < 0 || x >= diameter || y >= diameter)
        return false;
    x -= radius;
    y -= radius;
    return x * x + y * y < radius * radius;
}

TapMap menuTaps(const Face& face) {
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

Key TapMap::at(int x, int y) const {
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
