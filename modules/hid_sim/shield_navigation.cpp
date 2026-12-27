#include "shield_navigation.h"

namespace sim {
namespace {
using media_keys::NavigationKey;
using puck::Key;
using puck::Millis;

NavigationKey encode(Key key) {
    switch (key) {
    case Key::navUp:
        return NavigationKey::up;
    case Key::navDown:
        return NavigationKey::down;
    case Key::navLeft:
        return NavigationKey::left;
    case Key::navRight:
        return NavigationKey::right;
    case Key::select:
        return NavigationKey::select;
    case Key::navBack:
        return NavigationKey::back;
    case Key::navHome:
        return NavigationKey::home;
    default:
        return NavigationKey::neutral;
    }
}
} // namespace

void ShieldNavigation::sync(bool connected, bool selected, Millis now) {
    if (!connected)
        subscription = 0;
    else if (!subscription) {
        // Token zero means disconnected.
        generation = generation % UINT16_MAX + 1;
        subscription = generation;
        notify({subscription}, now); // Neutral before the first key on a new subscription.
    }
    notify(keys.route(selected ? subscription : 0), now);
}

void ShieldNavigation::press(Key button, Millis now, bool fromKeyboard) {
    const auto report = keys.press(encode(button), now);
    if (!report)
        return;
    last = button;
    notify(report, now);
    if (!fromKeyboard)
        release(now);
}

void ShieldNavigation::notify(media_keys::NavigationReport report, Millis now) const {
    if (!report || report.link != subscription)
        return;
    const auto channel = "Bluetooth HID report " + std::to_string(media_keys::navigationId) + " link " +
                         std::to_string(report.link) + " byte " + std::to_string(report.payload());
    if (report.payload())
        log.media(now, puck::Scene::shield, last, channel.c_str());
    else
        log.line(now, "Shield neutral via " + channel);
}
} // namespace sim
