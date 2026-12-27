#pragma once
#include "ui/action_names.h"
#include <algorithm>
#include <initializer_list>
#include <iterator>

namespace page_config {
// Shared actions. Shortcuts also offer local Home and Back, and omit "none".
inline constexpr std::initializer_list<puck::Key> homeKeys{
    puck::Key::none,         puck::Key::favorites, puck::Key::scenes,    puck::Key::settings,
    puck::Key::playerKeypad, puck::Key::mute,      puck::Key::previous,  puck::Key::next,
    puck::Key::play,         puck::Key::playOnly,  puck::Key::pauseOnly, puck::Key::navHome,
    puck::Key::navBack};

inline const char* actionTitle(puck::Key key) {
    switch (key) {
    case puck::Key::favorites:
        return "Favorites";
    case puck::Key::home:
        return "Puck Home";
    case puck::Key::navHome:
        return "Player Home";
    case puck::Key::navBack:
        return "Player Back";
    case puck::Key::pageBack:
        return "Back on puck";
    default:
        return nullptr;
    }
}

inline const char* actionText(puck::Key key) {
    const auto* word = std::find_if(std::begin(puck::actionNames), std::end(puck::actionNames),
                                    [key](const auto& action) { return action.key == key; });
    return word != std::end(puck::actionNames) ? word->text : nullptr;
}
} // namespace page_config
