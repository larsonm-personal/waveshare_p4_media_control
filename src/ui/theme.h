#pragma once
#include <optional>

namespace puck {
using Ink = unsigned; // 0xRRGGBB

// A dial carries its own palette. Omitted fills keep the different shades
// used by each page. A supplied fill applies across all pages.
struct Theme {
    Ink text = 0xf0f5f9, secondary = 0x9baeba, accent = 0x77f2ce, warning = 0xff937c;
    std::optional<Ink> background, button, highlight, track, onAccent, border;

    // Pixel sizes from the built-in Montserrat fonts.
    int labelSize = 18, sceneSize = 22, readoutSize = 48;
    int buttonRadius = 27, progressHeight = 5;
};

inline constexpr Theme defaultTheme{};
} // namespace puck
