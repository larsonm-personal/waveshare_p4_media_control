#pragma once
#include <navigation_keys.h>
#include <output_log.h>
#include <ui/actions.h>
#include <utility>

namespace sim {
// One simulated Shield subscription. Each reconnect reuses the BLE handle
// but gets a fresh application token. The phone has no navigation input.
class ShieldNavigation {
public:
    explicit ShieldNavigation(puck::OutputLog output) : log(std::move(output)) {}
    void sync(bool connected, bool selected, puck::Millis now);
    bool routed() const { return keys.destination() != 0; }
    void press(puck::Key button, puck::Millis now, bool fromKeyboard);
    void release(puck::Millis now) { notify(keys.release(), now); }
    void tick(puck::Millis now) { notify(keys.tick(now), now); }

private:
    void notify(media_keys::NavigationReport report, puck::Millis now) const;
    puck::OutputLog log;
    media_keys::Link subscription = 0, generation = 0;
    media_keys::NavigationKeys keys;
    puck::Key last = puck::Key::none;
};
} // namespace sim
