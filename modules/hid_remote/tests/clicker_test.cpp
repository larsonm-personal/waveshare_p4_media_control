#include <clicker.h>
#include <examples/example_clicker.h>
#include <iostream>

using namespace media_keys;
namespace sample = example_clicker;
#define CHECK(expr)                                                                                          \
    do {                                                                                                     \
        if (!(expr)) {                                                                                       \
            std::cerr << __LINE__ << " failed " #expr "\n";                                                  \
            return 1;                                                                                        \
        }                                                                                                    \
    } while (false)

int main() {
    Clicker clicker;
    auto press = [&](std::uint8_t value) { return clicker.input(sample::id, &value, 1); };
    CHECK(!press(sample::next));
    CHECK(clicker.open(sample::descriptor, sizeof sample::descriptor));
    CHECK(!press(sample::volume));
    CHECK(press(sample::playPause) == Key::playPause);
    CHECK(!press(sample::playPause));
    const std::uint8_t zero[2]{};
    CHECK(!clicker.input(2, zero, 1)); // keyboard release
    CHECK(!clicker.input(0, zero, 1));
    CHECK(!clicker.input(sample::id, zero, 2));
    CHECK(press(0) == Key::up);
    CHECK(!press(0));

    CHECK(!press(sample::previous | sample::next));
    CHECK(!press(sample::next));
    CHECK(!press(0));
    CHECK(press(sample::previous) == Key::previous);
    clicker.close();
    CHECK(!clicker.ready() && !press(0));

    // A different remote sends one little-endian usage, with no report ID.
    constexpr std::uint8_t codes[] = {0x05, 0x0c, 0x09, 1, 0xa1, 1,  0x15, 0, 0x26, 0xff, 3,   0x19,
                                      0,    0x2a, 0xff, 3, 0x75, 16, 0x95, 1, 0x81, 0,    0xc0};
    constexpr std::uint8_t skip[] = {0xb5, 0};
    CHECK(clicker.open(codes, sizeof codes));
    CHECK(!clicker.input(1, skip, 2));
    CHECK(!clicker.input(0, skip, 1));
    CHECK(clicker.input(0, skip, 2) == Key::next);
    CHECK(clicker.input(0, zero, 2) == Key::up);
    CHECK(!clicker.open(codes, 3));
    CHECK(!clicker.input(0, skip, 2));

    // A keyboard alone cannot be learned as a media clicker.
    constexpr std::uint8_t keyboard[] = {0x05, 1,    0x09, 6,    0xa1, 1,    0x05, 7,    0x09, 4,   0x15,
                                         0,    0x25, 1,    0x75, 1,    0x95, 1,    0x81, 2,    0xc0};
    CHECK(!clicker.open(keyboard, sizeof keyboard));
    std::cout << "HID clicker checks passed\n";
}
