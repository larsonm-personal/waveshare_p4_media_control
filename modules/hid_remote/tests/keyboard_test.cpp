#include <keyboard.h>
#include <examples/example_keyboard.h>
#include <iostream>

namespace sample = example_keyboard;
using media_keys::Keyboard;
using media_keys::KeyPressMatcher;
using media_keys::Press;

#define CHECK(expr)                                                                                          \
    do {                                                                                                     \
        if (!(expr)) {                                                                                       \
            std::cerr << __LINE__ << " failed " #expr "\n";                                                  \
            return 1;                                                                                        \
        }                                                                                                    \
    } while (false)

int main() {
    constexpr std::uint8_t ctrl = 1, shift = 2, alt = 4, gui = 8, rightCtrl = 16;
    constexpr std::uint8_t comma = 0x36, one = 0x1e;
    Keyboard keyboard;
    KeyPressMatcher matcher;
    auto report = [&](std::uint8_t mods, std::uint8_t first, std::uint8_t second = 0) {
        const std::uint8_t data[] = {mods, 0, first, second, 0, 0, 0, 0};
        const auto keys = keyboard.input(0, data, sizeof data);
        return keys && matcher.classify(*keys) == Press::shortcut;
    };

    CHECK(keyboard.open(sample::array, sizeof sample::array));
    CHECK(!report(0, 0));
    CHECK(!report(ctrl, 0));
    CHECK(report(ctrl, comma));
    CHECK(!report(ctrl, 0, comma)); // Reordering array slots is still the same key.
    CHECK(!report(0, comma));
    CHECK(!report(ctrl, comma));
    CHECK(!report(ctrl, 0));
    CHECK(report(ctrl, one));
    CHECK(!report(ctrl, 0));
    CHECK(report(rightCtrl, comma));
    CHECK(!report(0, 0));

    CHECK(!report(0, one));
    CHECK(!report(ctrl, one)); // Late modifier
    CHECK(!report(0, 0));
    CHECK(!report(ctrl | alt, one));
    CHECK(!report(ctrl, one)); // Removing Alt is not a new press.
    CHECK(!report(0, 0));
    CHECK(!report(ctrl | gui, one));
    CHECK(!report(0, 0));
    CHECK(report(alt | shift, comma));
    CHECK(!report(0, 0));
    CHECK(!report(ctrl, one, comma));
    CHECK(!report(ctrl, comma));
    CHECK(!report(ctrl, 0));
    CHECK(!report(ctrl, one)); // Ambiguity needs full release.
    CHECK(!report(0, 0));
    CHECK(!report(ctrl, 1)); // Rollover
    CHECK(!report(ctrl, one));
    CHECK(!report(0, 0));
    CHECK(report(ctrl, one));

    keyboard.close();
    matcher.reset();
    CHECK(!report(0, 0));
    CHECK(keyboard.open(sample::bitmap, sizeof sample::bitmap));
    std::uint8_t bits[14]{rightCtrl};
    bits[1 + one / 8] = 1 << (one % 8);
    auto bitmap = [&] { return keyboard.input(sample::bitmapId, bits, sizeof bits); };
    auto keys = bitmap();
    CHECK(keys && keys->ctrl && keys->usage == one && matcher.classify(*keys) == Press::none);
    std::uint8_t neutral[14]{};
    CHECK(!keyboard.input(0, neutral, sizeof neutral));
    CHECK(!keyboard.input(2, neutral, sizeof neutral));
    CHECK(!keyboard.input(7, neutral, 1)); // Consumer release
    CHECK(!keyboard.input(sample::bitmapId, neutral, sizeof neutral - 1));
    keys = keyboard.input(sample::bitmapId, neutral, sizeof neutral);
    CHECK(keys && matcher.classify(*keys) == Press::none);
    keys = bitmap();
    CHECK(keys && matcher.classify(*keys) == Press::shortcut);
    bits[1 + one / 8] = 0;
    keys = bitmap();
    CHECK(keys && matcher.classify(*keys) == Press::none);
    bits[0] = shift | ctrl;
    bits[1 + comma / 8] = 1 << (comma % 8);
    keys = bitmap();
    CHECK(keys && keys->ctrl && keys->shift && keys->usage == comma &&
          matcher.classify(*keys) == Press::shortcut);
    CHECK(!keyboard.open(sample::array, 3));
    CHECK(!bitmap());
    std::cout << "Keyboard report and shortcut checks passed\n";
}
