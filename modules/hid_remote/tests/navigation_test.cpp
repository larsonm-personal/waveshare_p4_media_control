#include "navigation_keys.h"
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
    using K = NavigationKey;
    NavigationKeys keys;
    CHECK(!keys.press(K::right, 0));
    CHECK(!keys.route(4));
    CHECK(keys.press(K::right, 0).payload() == 8);
    CHECK(!keys.press(K::right, 1) && !keys.press(K::left, 2));
    CHECK(!keys.tick(54));
    const auto neutral = keys.tick(55);
    CHECK(neutral.link == 4 && !neutral.payload());
    CHECK(!keys.tick(499) && keys.tick(500).key == K::right);
    CHECK(keys.tick(555).link == 4);
    CHECK(!keys.tick(679) && keys.tick(680).key == K::right);
    // A late tick delivers only a release, not every missed repeat.
    CHECK(keys.tick(5000).link == 4 && !keys.tick(5000) && !keys.tick(5124));
    CHECK(keys.tick(5125).key == K::right);
    const auto release = keys.route(5);
    CHECK(release.link == 4 && !release.payload());
    CHECK(!keys.tick(7000) && !keys.release());
    for (auto key : {K::back, K::home, K::select}) {
        CHECK(keys.press(key, 8000).link == 5);
        CHECK(keys.tick(8100).link == 5);
        CHECK(!keys.tick(9000) && !keys.release());
    }
    CHECK(keys.press(K::down, 10000).key == K::down);
    CHECK(keys.release().link == 5 && !keys.tick(11000));
    CHECK(keys.press(K::up, 11000).link == 5);
    CHECK(keys.route(0).link == 5);
    CHECK(!keys.route(6) && !keys.release());
}
