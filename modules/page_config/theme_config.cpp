#include "theme_config.h"
#include <charconv>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <nlohmann/json.hpp>

namespace page_config {
namespace {
using Json = nlohmann::json;
using puck::Ink;
using puck::Theme;

Ink rgb(const Json& value, const std::string& name) {
    if (value.is_string()) {
        const auto& hex = value.get_ref<const std::string&>();
        if (hex.size() == 7 && hex[0] == '#') {
            Ink color;
            const auto end = hex.data() + hex.size();
            const auto result = std::from_chars(hex.data() + 1, end, color, 16);
            if (result.ec == std::errc{} && result.ptr == end)
                return color;
        }
    }
    throw std::runtime_error("Expected #RRGGBB at display.theme.colors." + name);
}

std::string hexColor(Ink color) {
    char text[8];
    std::snprintf(text, sizeof text, "#%06X", color);
    return text;
}

void readColors(Theme& theme, const Json& colors) {
    if (!colors.is_object())
        throw std::runtime_error("Expected an object at display.theme.colors");
    for (const auto& [key, value] : colors.items()) {
        if (key == "text")
            theme.text = rgb(value, key);
        else if (key == "secondary")
            theme.secondary = rgb(value, key);
        else if (key == "accent")
            theme.accent = rgb(value, key);
        else if (key == "warning")
            theme.warning = rgb(value, key);
        else if (key == "background")
            theme.background = rgb(value, key);
        else if (key == "button")
            theme.button = rgb(value, key);
        else if (key == "highlight")
            theme.highlight = rgb(value, key);
        else if (key == "track")
            theme.track = rgb(value, key);
        else if (key == "on_accent")
            theme.onAccent = rgb(value, key);
        else if (key == "border")
            theme.border = rgb(value, key);
        else
            throw std::runtime_error("Unknown color in display.theme.colors");
    }
}

int pixels(const Json& value, const char* name, int low, int high) {
    if (!value.is_number_integer() || value < low || value > high)
        throw std::runtime_error(std::string("Expected ") + std::to_string(low) + " to " +
                                 std::to_string(high) + " pixels at display.theme." + name);
    return value.get<int>();
}

void readFonts(Theme& theme, const Json& fonts) {
    if (!fonts.is_object())
        throw std::runtime_error("Expected an object at display.theme.fonts");
    for (const auto& [key, value] : fonts.items()) {
        if (key == "label") {
            if (!value.is_number_integer() || (value != 16 && value != 18 && value != 20))
                throw std::runtime_error("Expected 16, 18 or 20 at display.theme.fonts.label");
            theme.labelSize = value.get<int>();
        } else if (key == "scene") {
            if (!value.is_number_integer() || (value != 18 && value != 20 && value != 22 && value != 24))
                throw std::runtime_error("Expected 18, 20, 22 or 24 at display.theme.fonts.scene");
            theme.sceneSize = value.get<int>();
        } else if (key == "readout") {
            if (!value.is_number_integer() || (value != 36 && value != 48))
                throw std::runtime_error("Expected 36 or 48 at display.theme.fonts.readout");
            theme.readoutSize = value.get<int>();
        } else
            throw std::runtime_error("Unknown font role in display.theme.fonts");
    }
}
} // namespace

Theme readTheme(const Json& value) {
    if (!value.is_object())
        throw std::runtime_error("Expected an object at display.theme");
    Theme theme;
    for (const auto& [key, item] : value.items()) {
        if (key == "colors")
            readColors(theme, item);
        else if (key == "fonts")
            readFonts(theme, item);
        else if (key == "button_radius")
            theme.buttonRadius = pixels(item, "button_radius", 0, 27);
        else if (key == "progress_height")
            theme.progressHeight = pixels(item, "progress_height", 2, 10);
        else
            throw std::runtime_error("Unknown style in display.theme");
    }
    return theme;
}

Json writeTheme(const Theme& t) {
    Json colors{{"text", hexColor(t.text)},
                {"secondary", hexColor(t.secondary)},
                {"accent", hexColor(t.accent)},
                {"warning", hexColor(t.warning)}};
    if (t.background)
        colors["background"] = hexColor(*t.background);
    if (t.button)
        colors["button"] = hexColor(*t.button);
    if (t.highlight)
        colors["highlight"] = hexColor(*t.highlight);
    if (t.track)
        colors["track"] = hexColor(*t.track);
    if (t.onAccent)
        colors["on_accent"] = hexColor(*t.onAccent);
    if (t.border)
        colors["border"] = hexColor(*t.border);
    return {{"colors", colors},
            {"fonts", {{"label", t.labelSize}, {"scene", t.sceneSize}, {"readout", t.readoutSize}}},
            {"button_radius", t.buttonRadius},
            {"progress_height", t.progressHeight}};
}
} // namespace page_config
