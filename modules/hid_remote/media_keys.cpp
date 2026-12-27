#include "media_keys.h"

namespace media_keys {
std::uint8_t Report::payload() const {
    switch (key) {
    case Key::playPause:
        return 1;
    case Key::next:
        return 2;
    case Key::previous:
        return 4;
    default:
        return 0;
    }
}

Report Router::route(Link next) {
    if (next == output)
        return {};
    const Report release = sent ? Report{output, Key::up} : Report{};
    output = next;
    sent = false;
    // Keep the physical key latched until it comes up, even across reconnect.
    return release;
}

Report Router::keypad(Key key) {
    if (key == Key::up) {
        down = false;
        if (!sent)
            return {};
        sent = false;
        return {output, Key::up};
    }
    const Report press{output, key};
    if (down || !press.payload())
        return {};
    down = true;
    sent = output != 0;
    return sent ? press : Report{};
}

std::array<Report, 2> Router::tap(Key key) const {
    const Report press{output, key};
    if (!output || down || !press.payload())
        return {};
    return {press, Report{output, Key::up}};
}
} // namespace media_keys
