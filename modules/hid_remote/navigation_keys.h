#pragma once
#include "media_keys.h"

namespace media_keys {
// Bit values in the second Consumer Control input report.
enum class NavigationKey : std::uint8_t {
    neutral = 0,
    up = 1,
    down = 2,
    left = 4,
    right = 8,
    select = 16,
    back = 32,
    home = 64
};

struct NavigationReport {
    Link link = 0;
    NavigationKey key = NavigationKey::neutral;
    explicit operator bool() const { return link != 0; }
    std::uint8_t payload() const { return static_cast<std::uint8_t>(key); }
};

// Supply fresh, unmodified key-downs and release on key-up, cancellation
// or keyboard loss. Send at most one report per tick, even after a stall.
class NavigationKeys {
public:
    NavigationReport route(Link next);
    NavigationReport press(NavigationKey key, std::uint64_t now);
    NavigationReport tick(std::uint64_t now);
    NavigationReport release();
    Link destination() const { return output; }

private:
    Link output = 0;
    NavigationKey held = NavigationKey::neutral;
    bool down = false;
    std::uint64_t due = 0;
    std::uint64_t repeatAt = 0;
};
} // namespace media_keys
