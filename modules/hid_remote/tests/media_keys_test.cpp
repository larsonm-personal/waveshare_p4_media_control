#include "media_keys.h"
#include <iostream>

using namespace media_keys;
#define CHECK(expr)                                                                                          \
    do {                                                                                                     \
        if (!(expr)) {                                                                                       \
            std::cerr << __LINE__ << " failed " #expr "\n";                                                  \
            return 1;                                                                                        \
        }                                                                                                    \
    } while (false)

int main() {
    constexpr Link phone = 1, tv = 2;
    Router keys;
    CHECK(!keys.tap(Key::playPause)[0]);
    CHECK(!keys.keypad(Key::playPause));
    CHECK(!keys.route(phone));
    CHECK(!keys.keypad(Key::playPause)); // held before the link came up
    CHECK(!keys.keypad(Key::up));

    const auto tap = keys.tap(Key::playPause);
    CHECK(tap[0].link == phone && tap[0].payload() == 1);
    CHECK(tap[1].link == phone && tap[1].payload() == 0);
    CHECK(keys.tap(Key::next)[0].payload() == 2);
    CHECK(keys.tap(Key::previous)[0].payload() == 4);
    CHECK(!keys.tap(Key::up)[0]);
    CHECK(!keys.keypad(static_cast<Key>(0xe9))); // volume up belongs elsewhere
    CHECK(!keys.held());

    CHECK(keys.keypad(Key::next).payload() == 2);
    CHECK(!keys.keypad(Key::next) && !keys.route(phone));
    CHECK(!keys.tap(Key::playPause)[0]); // don't release the keypad's key
    const auto release = keys.route(tv);
    CHECK(release.link == phone && release.payload() == 0);
    CHECK(!keys.keypad(Key::next) && !keys.keypad(Key::up));
    CHECK(keys.keypad(Key::previous).link == tv);
    CHECK(keys.route(0).link == tv);
    CHECK(!keys.route(tv) && !keys.keypad(Key::previous));
    CHECK(!keys.keypad(Key::up));

    CHECK(keys.keypad(Key::playPause).link == tv);
    const auto unplug = keys.keypad(Key::up);
    CHECK(unplug.link == tv && unplug.payload() == 0);
    CHECK(!keys.keypad(Key::up) && !keys.held());
    CHECK(keys.tap(Key::playPause)[0].link == tv);
}
