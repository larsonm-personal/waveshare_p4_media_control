#include "keyboard.h"
#include "input_report.h"
#include <utility>

namespace media_keys {
struct Keyboard::Map {
    hid::BoolVector keys;
    InputReport report;

    KeyboardState state() const {
        KeyboardState result;
        result.ctrl = keys[hid::USAGE_KEYBOARD_LEFT_CONTROL] || keys[hid::USAGE_KEYBOARD_RIGHT_CONTROL];
        result.shift = keys[hid::USAGE_KEYBOARD_LEFT_SHIFT] || keys[hid::USAGE_KEYBOARD_RIGHT_SHIFT];
        result.alt = keys[hid::USAGE_KEYBOARD_LEFT_ALT] || keys[hid::USAGE_KEYBOARD_RIGHT_ALT];
        result.gui = keys[hid::USAGE_KEYBOARD_LEFT_GUI] || keys[hid::USAGE_KEYBOARD_RIGHT_GUI];

        // Usage zero is array padding. Usages 1-3 report keyboard errors.
        for (unsigned i = 1; i < hid::KeyboardConfig::NUM_KEYS; ++i) {
            if (!keys[i] || (i >= hid::USAGE_KEYBOARD_LEFT_CONTROL && i <= hid::USAGE_KEYBOARD_RIGHT_GUI))
                continue;
            if (i <= hid::USAGE_KEYBOARD_ERROR_UNDEFINED || result.usage) {
                result.usage = 0;
                result.ambiguous = true;
                break;
            }
            result.usage = static_cast<std::uint8_t>(i);
        }
        return result;
    }
};

Keyboard::Keyboard() = default;
Keyboard::~Keyboard() = default;

bool Keyboard::open(const std::uint8_t* descriptor, std::size_t size) {
    close();
    if (!descriptor || !size)
        return false;
    auto next = std::make_unique<Map>();
    hid::KeyboardConfig config;
    if (!next->report.configure(config.Init(&next->keys), descriptor, size))
        return false;
    map = std::move(next);
    return true;
}

void Keyboard::close() {
    map.reset();
}

std::optional<KeyboardState> Keyboard::input(std::uint8_t id, const std::uint8_t* data, std::size_t size) {
    if (!map || !map->report.parse(id, data, size))
        return {};
    return map->state();
}

Press KeyPressMatcher::classify(const KeyboardState& keys) {
    if (keys.ambiguous) {
        reset();
        return Press::none;
    }
    if (!keys.usage) {
        held = false;
        if (!keys.ctrl && !keys.alt && !keys.shift && !keys.gui)
            blocked = false;
        return Press::none;
    }
    if (blocked || held)
        return Press::none;
    // Even an unmodified letter consumes the press. Adding Ctrl later cannot fire it.
    held = true;
    if (!keys.ctrl && !keys.alt && !keys.gui && !keys.shift)
        return Press::plain;
    return !keys.gui && keys.ctrl != keys.alt ? Press::shortcut : Press::none;
}
} // namespace media_keys
