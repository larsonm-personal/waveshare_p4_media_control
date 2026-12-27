#pragma once
#include "puck.h"

namespace puck::ui {
constexpr int navY = bottomBar.y;

bool insideDial(int x, int y);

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
TapMap menuTaps(const Face& face);
} // namespace puck::ui
