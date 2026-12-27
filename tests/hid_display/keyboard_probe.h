#pragma once
#include <examples/example_keyboard.h>
#include <keyboard.h>
#include <charconv>
#include <optional>
#include <string>
#include <string_view>

namespace trial {
// A fresh plain usage starts a press. Zero releases it, including when
// disconnecting. Invalid and duplicate reports leave the current key alone.
class KeyboardProbe {
public:
    std::optional<unsigned> event(std::string_view value) {
        shortcut.reset();
        if (value == "drop" || value == "array" || value == "bitmap") {
            matcher.reset();
            ctrl = false;
            held = 0;
            keyboard.close();
            count = 0;
            status = "KBD disconnected";
            if (value == "drop")
                return 0;
            using namespace example_keyboard;
            const bool linked =
                value == "array" ? keyboard.open(array, sizeof array) : keyboard.open(bitmap, sizeof bitmap);
            status = linked ? "KBD ready" : "KBD rejected";
            return 0;
        }

        // Hex bytes on the demo UART. First byte is the GATT Report Reference ID.
        std::uint8_t bytes[15]{};
        if (value.size() < 4 || value.size() % 2 || value.size() > 2 * sizeof bytes)
            return {};
        const auto size = value.size() / 2;
        for (std::size_t i = 0; i < size; ++i) {
            const auto* start = value.data() + i * 2;
            auto result = std::from_chars(start, start + 2, bytes[i], 16);
            if (result.ec != std::errc{} || result.ptr != start + 2)
                return {};
        }
        const auto keys = keyboard.input(bytes[0], bytes + 1, size - 1);
        if (!keys)
            return {};
        ctrl = keys->ctrl && !keys->ambiguous && !keys->gui && !keys->alt;
        const auto press = matcher.classify(*keys);
        if (press == media_keys::Press::plain) {
            held = keys->usage;
            return held;
        }
        if (held &&
            (keys->usage != held || keys->ambiguous || keys->ctrl || keys->alt || keys->shift || keys->gui)) {
            held = 0;
            return 0;
        }
        if (press != media_keys::Press::shortcut)
            return {};

        shortcut = *keys;
        status = "KBD " + std::to_string(++count) + (keys->ctrl ? " Ctrl" : " Alt");
        if (keys->shift)
            status += "+Shift";
        status += " " + std::to_string(keys->usage);
        return {};
    }

    bool ctrl = false;
    std::optional<media_keys::KeyboardState> shortcut;
    std::string status;

private:
    media_keys::Keyboard keyboard;
    media_keys::KeyPressMatcher matcher;
    unsigned held = 0, count = 0;
};
} // namespace trial
