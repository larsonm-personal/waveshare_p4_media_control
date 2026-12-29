#include "denon_dial.h"
#include <puck_menu.inc>
#include <utility>

namespace puck {
DenonDial::DenonDial(Millis now, const Settings& settings, const PageBindings& pages) {
    power.accept(now, Key::wake);
    face.settings = settings;
    face.pages = pages;
    face.syncSettings();
    compose(now);
}

void DenonDial::begin(Millis now) {
    started = now;
}

void DenonDial::finish(std::optional<denon::Reading> result, Millis now, bool pollDetails) {
    if (!started)
        return;
    if (result)
        poll.record(std::move(*result), *started, now, pollDetails);
    else
        poll.failed("No data", now);
    started.reset();
    compose(now);
}

PlayerMatch DenonDial::observe(std::string input, PlayerReport report, Millis now) {
    const auto match = report.match(poll, input, now);
    if (match == PlayerMatch::attached)
        player = AttachedPlayer{std::move(input), std::move(report)};
    else if (match == PlayerMatch::idle || match == PlayerMatch::inactive)
        player.reset();
    else
        return match; // A late or unrelated report cannot evict the current player.
    compose(now);
    return match;
}

void DenonDial::compose(Millis now) {
    shown = poll.status(now);
    const auto sample = poll.reading(now);
    auto next = sample ? denonFace(*sample, face.settings) : denonIdle(poll.unavailable(now), face.settings);
    if (player && player->report.match(poll, player->input, now) != PlayerMatch::attached)
        player.reset();
    if (player) {
        next.observer = "ROOM DIRECT";
        player->report.showOnReceiver(next, now);
    }
    next.observerSettings = true;
    next.pages = face.pages;
    next.view = face.view;
    next.list = face.list;
    next.screen = power.screen;
    face = std::move(next);
}

void DenonDial::press(Key key, Millis now) {
    if (power.accept(now, key))
        abi::navigate(*menu, face, PK_MENU_PRESS, key);
    compose(now);
}

bool DenonDial::turn(int steps, Millis now) {
    if (!steps || !power.accept(now, Key::none, true))
        return false;
    const bool waking = face.screen != power.screen;
    face.screen = power.screen;
    if (!face.scrolling())
        return waking;
    abi::turnList(*menu, face, steps);
    return true;
}

bool DenonDial::tick(Millis now) {
    const auto* zone = poll.currentZone(now);
    power.update(now, zone && zone->power == denon::Power::on, face.settings);
    if (shown != poll.status(now) || face.screen != power.screen || (player && !player->report.fresh(now))) {
        compose(now);
        return true;
    }
    if (!player || !face.playing || face.progress < 0 || player->report.rate <= 0 ||
        face.view != View::home || face.screen != Screen::awake)
        return false;
    const auto time = face.time;
    const auto progress = face.progress;
    player->report.showClock(face, now);
    return face.time != time || face.progress != progress;
}
} // namespace puck
