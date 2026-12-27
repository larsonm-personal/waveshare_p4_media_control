#include "navigation_keys.h"
#include <algorithm>

namespace media_keys {
namespace {
// A short pulse leaves auto-repeat to one clock. The peer never sees a
// continuously held arrow. Timings are simulator defaults for play testing.
constexpr std::uint64_t pulse = 55, initialDelay = 500, interval = 180;
bool arrow(NavigationKey key) {
    return key == NavigationKey::up || key == NavigationKey::down || key == NavigationKey::left ||
           key == NavigationKey::right;
}
} // namespace

NavigationReport NavigationKeys::route(Link next) {
    if (output == next)
        return {};
    const auto old = release();
    output = next;
    return old;
}

NavigationReport NavigationKeys::press(NavigationKey key, std::uint64_t now) {
    if (!output || held != NavigationKey::neutral || key == NavigationKey::neutral)
        return {};
    held = key;
    down = true;
    due = now + pulse;
    repeatAt = now + initialDelay;
    return {output, key};
}

NavigationReport NavigationKeys::tick(std::uint64_t now) {
    if (held == NavigationKey::neutral || now < due)
        return {};
    if (down) {
        down = false;
        // A late release still needs a gap before the next tap.
        due = std::max(repeatAt, now + interval - pulse);
        return {output};
    }
    if (!arrow(held))
        return {};
    down = true;
    due = now + pulse;
    repeatAt = now + interval;
    return {output, held};
}

NavigationReport NavigationKeys::release() {
    held = NavigationKey::neutral;
    if (!down)
        return {};
    down = false;
    return {output};
}
} // namespace media_keys
