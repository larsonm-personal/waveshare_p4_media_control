#pragma once
#include "puck.h"
#include <algorithm>
#include <iterator>

namespace puck {
// Physical Keyboard/Keypad usages. Local Home/Back actions never appear here.
struct PlayerButton {
    unsigned usage;
    Key key;
    const char* command;
};
inline constexpr PlayerButton playerButtons[] = {
    {0x52, Key::navUp, "up"},       {0x51, Key::navDown, "down"},  {0x50, Key::navLeft, "left"},
    {0x4f, Key::navRight, "right"}, {0x28, Key::select, "select"}, {0x29, Key::navBack, "back"},
    {0x4a, Key::navHome, "home"}};

// A player may offer separate Play and Pause without a reliable toggle.
struct PlaybackButton {
    Key key;
    const char* command;
};
inline constexpr PlaybackButton playbackButtons[] = {{Key::play, "toggle"},
                                                     {Key::playOnly, "play"},
                                                     {Key::pauseOnly, "pause"},
                                                     {Key::previous, "previous"},
                                                     {Key::next, "next"}};

inline const char* navigationCommand(Key key) {
    const auto it = std::find_if(std::begin(playerButtons), std::end(playerButtons),
                                 [key](const PlayerButton& button) { return button.key == key; });
    return it == std::end(playerButtons) ? nullptr : it->command;
}

// A chooser owns plain keys, even with player forwarding disabled. Arrow
// keys only move the highlight. Enter goes through the tap dispatcher.
inline Key keyboardNavigation(Face& face, unsigned usage) {
    if (face.restore == Restore::confirm || face.screen != Screen::awake)
        return Key::none;
    if (face.choiceList()) {
        if (usage == 0x29)
            return face.menuBindings().back;
        auto& cursor = face.choices.cursor;
        auto& list = face.list;
        if (list.count && (usage == 0x51 || usage == 0x52)) {
            if (cursor < 0)
                cursor = face.choices.current;
            cursor =
                cursor < 0 ? list.first : std::clamp(cursor + (usage == 0x51 ? 1 : -1), 0, list.count - 1);
            const int top = cursor * ListWindow::rowHeight - list.position();
            list.scrollPixels(top - std::clamp(top, 0, (ListWindow::visible - 1) * ListWindow::rowHeight));
        }
        if ((usage == 0x28 || usage == 0x58) && cursor >= list.first && cursor < list.count) {
            const auto key = static_cast<Key>(int(Key::row1) + cursor - list.first);
            if (face.selectedRow(key) == cursor)
                return key;
        }
        return Key::none;
    }
    if (face.view == View::favorites)
        return usage == 0x29 ? face.pages.favorites.center : Key::none;
    if (face.view == View::network)
        return usage == 0x29 ? face.pages.network.back : Key::none;
    if (!face.pages.followPlayer)
        return Key::none;
    if (face.view == View::settings || face.view == View::scenes)
        return usage == 0x29 ? Key::home : Key::none;
    if ((face.view != View::home && face.view != View::keypad) || !face.controls.navigation)
        return Key::none;
    if (usage == 0x58) // Keypad Enter
        return Key::select;
    const auto it = std::find_if(std::begin(playerButtons), std::end(playerButtons),
                                 [usage](const PlayerButton& button) { return button.usage == usage; });
    return it == std::end(playerButtons) ? Key::none : it->key;
}
} // namespace puck
