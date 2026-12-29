#include "theme_config.h"
#include <puck.h>
#include <puck_documents.hpp>
#include <charconv>
#include <cstdio>
#include <string>

namespace page_config {
using Json = nlohmann::json;
using puck::Ink;
using puck::Theme;

static Ink rgb(const Json& value) {
    const auto& code = value.get_ref<const std::string&>();
    Ink color{};
    std::from_chars(code.data() + 1, code.data() + code.size(), color, 16);
    return color;
}
static std::string hexColor(Ink color) {
    char text[8];
    std::snprintf(text, sizeof text, "#%06X", color);
    return text;
}

// Unpack after Rust checked the exact same tree. The page planner and
// settings reader share a single generated list of theme properties.
#include <puck_style.inc>

Theme readTheme(const Json& value) {
    puck::abi::Documents().check(value.dump(), PK_SECTION_THEME, false);
    return unpack(value);
}

puck::Settings readDisplay(const Json& display, bool timers) {
    puck::abi::Documents().check(display.dump(), timers ? PK_SECTION_TIMERS : PK_SECTION_OPTIONS, false);
    puck::Settings settings;
    if (timers && !display.empty()) {
        settings.darkAfter = 1000ULL * display.at("dark_after_seconds").get<unsigned>();
        settings.sleepAfter = 60000ULL * display.at("deep_sleep_after_minutes").get<unsigned>();
    }
    settings.elapsed = display.value("elapsed_time", settings.elapsed);
    settings.volumeRing = display.value("volume_ring", settings.volumeRing);
    settings.showAudio = display.value("show_audio", settings.showAudio);
    settings.showVideo = display.value("show_video", settings.showVideo);
    settings.remoteMinButtonPx = display.value("remote_min_button_px", settings.remoteMinButtonPx);
    if (display.contains("theme"))
        settings.theme = unpack(display.at("theme"));
    return settings;
}
} // namespace page_config
