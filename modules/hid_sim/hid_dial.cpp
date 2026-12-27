#include <ui/navigation.h>
#include "hid_dial.h"
#include <examples/example_clicker.h>
#include <limits>
#include <utility>

namespace sim {
using puck::Key;
using puck::Millis;
using puck::Scene;
using puck::View;
namespace {
using Usage = media_keys::Key;
using puck::RemoteState;
namespace sample = example_clicker;

std::uint8_t buttonValue(Usage key) {
    switch (key) {
    case Usage::playPause:
        return sample::playPause;
    case Usage::next:
        return sample::next;
    case Usage::previous:
        return sample::previous;
    default:
        return 0;
    }
}

std::size_t sceneIndex(const DialDefaults& config, const char* id) {
    for (std::size_t i = 1; i < config.targets.size(); ++i)
        if (config.targets[i].id == id)
            return i;
    return 0;
}

DialDefaults forDemo() {
    auto config = factoryDial();
    if (const auto phone = sceneIndex(config, "phone"))
        config.initial = phone;
    // Keep the dial visible while comparing codes or exercising link loss.
    config.settings.darkAfter = config.settings.sleepAfter = std::numeric_limits<Millis>::max();
    return config;
}
} // namespace

HidDial::HidDial(puck::OutputLog log, Millis now)
    : room(std::move(log), now, MockPlayer::Clock::elapsed, nullptr, forDemo()), shield(room.worker.output) {
    update(now);
}

Peer HidDial::active(Millis now) const {
    if (!room.worker.controls(now).playback)
        return Peer::none;
    switch (room.worker.attachedPlayer()) {
    case Scene::phone:
        return Peer::phone;
    case Scene::shield:
        return Peer::shield;
    default:
        return Peer::none;
    }
}

void HidDial::connectPhone() {
    if (pairing.bond(Peer::phone) == Bond::offline)
        pairing.toggle(Peer::phone);
    if (pairing.bond(Peer::phone) == Bond::saved)
        linked = Peer::phone;
}

bool HidDial::canFollow(Millis now) const {
    return room.worker.connected() && room.worker.seen().receiver.at(now) != av::Power::unknown;
}

Peer HidDial::linkControl(Millis now) const {
    if (canFollow(now))
        return active(now);
    // Keep the same disconnect/reconnect button after manual control stops.
    if (direct == Peer::shield || (direct == Peer::none && pairing.bond(Peer::shield) == Bond::offline))
        return Peer::shield;
    return Peer::phone;
}

bool HidDial::update(Millis now) {
    const bool changed = sync(now);
    shield.tick(now);
    return changed;
}

// Refresh routing before processing an event. Only the timer can repeat a
// direction, so a disconnect or key-up cannot trigger one last step.
bool HidDial::sync(Millis now) {
    const bool changed = room.worker.connected() && room.tick(now);
    const bool automatic = canFollow(now);
    const auto previous = linked;
    if (automatic)
        linked = active(now);
    // Only repaint a countdown or a temporary confirmation when it changes.
    const bool countdown = pairing.secondsLeft(now) != pairing.secondsLeft(lastTick);
    const bool clearNotice =
        direct == Peer::phone && lastPress && lastTick < lastPress + 1400 && now >= lastPress + 1400;
    lastTick = now;
    const bool expired = pairing.expire(now);
    if (pairing.bond(linked) != Bond::saved)
        linked = Peer::none;
    const bool shieldOn = pairing.bond(Peer::shield) == Bond::saved;
    if (automatic && direct == Peer::shield)
        shield.release(now); // Do not carry a manual hold into automatic control.
    if (automatic || pairing.open() || (direct == Peer::phone && linked != Peer::phone) ||
        (direct == Peer::shield && !shieldOn))
        direct = Peer::none;
    const bool input = pairing.page() == HidPairing::Page::test || pairing.bond(Peer::clicker) == Bond::saved;
    if (input && !clicker.ready())
        clicker.open(sample::descriptor, sizeof sample::descriptor);
    if (!input && clicker.ready()) {
        clicker.close();
        deliver(keys.keypad(Usage::up), now);
    }

    // After a LAN outage, require a fresh choice before forwarding any key.
    const bool enabled = !pairing.open() && (automatic || direct == Peer::phone);
    deliver(keys.route(enabled ? static_cast<media_keys::Link>(linked) : 0), now);
    const bool roomKeys = (room.face.view == View::home || room.face.view == View::keypad) &&
                          room.worker.navigation(now).player == Scene::shield;
    shield.sync(shieldOn, !pairing.open() && (automatic ? roomKeys : direct == Peer::shield), now);
    return expired || countdown || clearNotice || linked != previous || (changed && !pairing.open());
}

void HidDial::deliver(media_keys::Report report, Millis now) {
    // A key-up for a lost connection cannot be delivered to a different player.
    if (!report || pairing.bond(static_cast<Peer>(report.link)) != Bond::saved)
        return;
    const auto player = static_cast<Peer>(report.link) == Peer::phone ? Scene::phone : Scene::shield;
    if (report.key == Usage::up) {
        room.worker.output.line(now, std::string("Released key on ") + puck::name(player) +
                                         " via Bluetooth HID model");
        ++releases;
        return;
    }
    ++presses;
    last = report;
    lastPress = now;
    // The simulated player can respond without refreshing the room's readings.
    const auto key = report.key == Usage::playPause ? Key::play
                     : report.key == Usage::next    ? Key::next
                                                    : Key::previous;
    room.worker.output.media(now, player, key, "Bluetooth HID model");
    room.devices.player.press(player, key, now);
}

bool HidDial::turn(int steps, Millis now) {
    if (!canFollow(now) || pairing.open() || !room.turn(steps, now))
        return false;
    update(now);
    return true;
}

void HidDial::press(Key key, Millis now) {
    if (key == Key::none || pairing.expire(now))
        return; // ignore the expired page's tap
    sync(now);
    const bool automatic = canFollow(now);
    if (key == Key::playOnly || key == Key::pauseOnly) {
        // A HID remote can only toggle. Translate a discrete request with known playback.
        if (!automatic || active(now) == Peer::none || !puck::changesPlayback(key, room.worker.playing(now)))
            return;
        key = Key::play;
    }
    if (pairing.open()) {
        if (key == Key::closeMenu)
            pairing.close();
        else
            pairing.choose(key, now);
        if (automatic && !pairing.open() && key != Key::back && key != Key::closeMenu)
            room.press(Key::home, now);
    } else if (key == Key::settings) {
        pairing.devices();
    } else if (puck::navigationCommand(key)) {
        navigate(key, now, false);
    } else if (key == Key::play || key == Key::next || key == Key::previous) {
        const auto usage = key == Key::play   ? Usage::playPause
                           : key == Key::next ? Usage::next
                                              : Usage::previous;
        for (const auto report : keys.tap(usage))
            deliver(report, now);
    } else if (automatic) {
        room.press(key, now);
    } else if (key == Key::controlShield && pairing.bond(Peer::shield) == Bond::saved) {
        direct = Peer::shield;
    } else if (key == Key::connectRemote) {
        connectPhone();
    } else if (key == Key::useRemote && linked == Peer::phone) {
        direct = Peer::phone;
        lastPress = 0;
    } else if (key == Key::back || key == Key::scenes || key == Key::home ||
               (key >= Key::scene1 && key <= Key::scene4) || key == Key::off) {
        direct = Peer::none;
    }
    sync(now);
}

void HidDial::receive(std::uint8_t value, Millis now) {
    const auto key = clicker.input(sample::id, &value, 1);
    if (value && pairing.page() == HidPairing::Page::test)
        pairing.testClicker(key);
    else if (key == Usage::up)
        deliver(keys.keypad(Usage::up), now);
    else if (!pairing.open() && key == pairing.trigger())
        deliver(keys.keypad(pairing.button()), now);
}

void HidDial::navigate(Key key, Millis now, bool keyboard) {
    if (shield.routed()) {
        shield.press(key, now, keyboard);
        if (room.face.view == View::keypad)
            room.face.highlight = key;
    } else if (canFollow(now) &&
               (room.face.active != Scene::shield || pairing.bond(Peer::shield) == Bond::missing)) {
        // Unpaired Shield uses the Android TV model. Never replay a lost BLE key there.
        room.press(key, now);
    }
}

void HidDial::keyboard(unsigned usage, Millis now) {
    if (!usage) {
        shield.release(now);
        return;
    }
    if (pairing.open())
        return;
    sync(now);
    puck::Face face;
    show(face, now);
    const auto key = puck::keyboardNavigation(face, usage);
    if (puck::navigationCommand(key))
        navigate(key, now, true);
    else if (key != Key::none)
        room.press(key, now);
}

void HidDial::simulate(HidEvent event, Millis now) {
    if (pairing.expire(now))
        return;
    sync(now);
    const bool lan = room.worker.connected();
    switch (event) {
    case HidEvent::followPlayer:
    case HidEvent::keyboardOff:
        room.face.pages.followPlayer = event == HidEvent::followPlayer;
        if (!room.face.pages.followPlayer)
            shield.release(now);
        break;
    case HidEvent::handheld:
        shield.release(now);
        direct = Peer::none;
        room.devices.remoteInput(now, room.worker.output);
        break;
    case HidEvent::keypad:
        if (canFollow(now) && !pairing.open())
            room.press(Key::playerKeypad, now);
        break;
    case HidEvent::bluetooth:
        pairing.devices();
        break;
    case HidEvent::pairRequest:
    case HidEvent::badCode:
        pairing.request(event == HidEvent::pairRequest);
        break;
    case HidEvent::receiver:
        room.devices.setReceiverReporting(!room.devices.receiverReporting());
        break;
    case HidEvent::lan:
        // End a hold even when the returning room selects the same player.
        shield.release(now);
        deliver(keys.route(0), now);
        direct = Peer::none;
        if (lan)
            disconnectedAt = now;
        room.worker.setConnected(!lan, now);
        room.refresh(now); // Cancel pending level changes even across a brief outage.
        break;
    case HidEvent::phone:
    case HidEvent::shield: {
        // The Windows shortcuts press the same scene keys as the dial.
        const auto slot = sceneIndex(room.defaults, event == HidEvent::phone ? "phone" : "shield");
        direct = Peer::none;
        if (canFollow(now) && slot && slot <= puck::sceneKeys.size())
            room.press(puck::sceneKeys[slot - 1], now);
        break;
    }
    case HidEvent::clickerLink:
        pairing.toggle(Peer::clicker);
        break;
    case HidEvent::playerLink:
        if (!canFollow(now) && linkControl(now) == Peer::phone && linked != Peer::phone)
            connectPhone();
        else
            pairing.toggle(linkControl(now));
        break;
    case HidEvent::testPlay:
    case HidEvent::testNext:
    case HidEvent::testPrevious:
    case HidEvent::testVolume:
        receive(event == HidEvent::testPlay       ? sample::playPause
                : event == HidEvent::testNext     ? sample::next
                : event == HidEvent::testPrevious ? sample::previous
                                                  : sample::volume,
                now);
        receive(0, now);
        break;
    case HidEvent::clickerTap:
    case HidEvent::holdKey:
        receive(keys.held() ? 0 : buttonValue(pairing.trigger()), now);
        if (event == HidEvent::clickerTap)
            receive(0, now);
        break;
    }
    sync(now);
}

void HidDial::showRemote(puck::Face& face, Millis now) const {
    face.pages = room.face.pages;
    if (direct == Peer::shield) {
        face.view = View::keypad;
        face.remote = RemoteState::active;
        face.active = Scene::shield;
        face.controls.navigation = shield.routed();
        return;
    }
    face.view = View::remote;
    face.source = peerName(Peer::phone);
    face.controls.navigation = direct == Peer::none && pairing.bond(Peer::shield) == Bond::saved;
    face.controls.playback = direct == Peer::phone && !keys.held();
    if (direct == Peer::phone) {
        face.remote = RemoteState::active;
        face.detail = "Playback unknown";
        if (keys.held())
            face.notice = "Release clicker";
        else if (lastPress && now - lastPress < 1400)
            face.notice = std::string(keyName(last.key)) + " sent";
    } else {
        const bool saved = pairing.bond(Peer::phone) != Bond::missing;
        face.remote = linked == Peer::phone ? RemoteState::ready
                      : saved               ? RemoteState::saved
                                            : RemoteState::unpaired;
        face.detail = linked == Peer::phone ? "Media keys only" : saved ? "Saved device" : "No phone paired";
    }
}

HidState HidDial::show(puck::Face& face, Millis now) const {
    HidState hid{};
    const bool lan = room.worker.connected();
    const bool automatic = canFollow(now);
    if (automatic) {
        face = room.face;
        auto home = sim::showHome(face, room.worker, room.defaults.targets, room.devices.receiver(), now,
                                  room.buttons);
        room.level.show(face);
        hid.input = std::move(home.input);
        hid.status = std::move(home.status);
        hid.note = std::move(home.note);
        hid.retry = room.worker.status().phase == av::Phase::failed;
    } else {
        // Never show old volume, codecs or playback after losing the LAN.
        face = {};
        hid.input = lan                                  ? "Denon unavailable"
                    : now - disconnectedAt >= av::maxAge ? "Reading expired"
                                                         : "LAN offline";
    }
    const auto player = linkControl(now);
    const auto target = pairing.bond(player);
    const auto input = pairing.bond(Peer::clicker);
    // Snapshot rendering can outlive an observation between polling ticks.
    const bool ready = (automatic || direct == Peer::phone) && player != Peer::none &&
                       keys.destination() == static_cast<media_keys::Link>(player);
    hid.lan = lan;
    hid.receiver = room.devices.receiverReporting();
    hid.shieldKeys = shield.routed() && (automatic || direct == Peer::shield);
    hid.shieldLink = player == Peer::shield;
    hid.requesting = pairing.page() == HidPairing::Page::discover;
    hid.testing = pairing.page() == HidPairing::Page::test;
    hid.clickerSaved = input != Bond::missing;
    hid.clickerOn = input == Bond::saved;
    hid.held = keys.held();
    hid.playerSaved = target != Bond::missing;
    hid.playerOn = player == Peer::shield ? target == Bond::saved : linked == player && player != Peer::none;
    hid.peer = peerName(pairing.peer());
    hid.comparison = pairing.comparison();
    hid.clicker = input == Bond::missing   ? "Unpaired"
                  : input == Bond::offline ? "Offline"
                  : keys.held()            ? "Key held"
                                           : keyName(pairing.button());
    hid.target = ready ? peerName(player) : "None";
    hid.lastKey =
        last ? std::string(peerName(static_cast<Peer>(last.link))) + "   " + keyName(last.key) : "None";
    if (!face.warning && !hid.retry)
        hid.note = std::to_string(presses) + (presses == 1 ? " press" : " presses") + "   /   " +
                   std::to_string(releases) + (releases == 1 ? " release" : " releases");
    if (pairing.open()) {
        face.view = View::browser;
        face.menu = pairing.menu(linked, now);
        face.menu.source = puck::MenuSource::bluetooth;
        face.pages.menus = room.face.pages.menus;
        if (!automatic && pairing.page() == HidPairing::Page::devices)
            face.menu.rows[3] = {"Remote", "Return to Bluetooth control", true};
        face.list = {0, 4};
        face.controls = {};
        face.warning = false;
        hid.status = pairing.status();
        hid.note =
            hid.comparison.empty() ? "Media keys paused during setup" : "Accept or reject on the dial.";
    } else if (!automatic) {
        showRemote(face, now);
        if (direct == Peer::none && face.controls.navigation)
            face.notice = hid.input;
        hid.status = direct == Peer::shield  ? "Direct Shield"
                     : direct == Peer::phone ? "Phone remote"
                                             : "Routing paused";
    } else {
        if (face.active == Scene::shield && pairing.bond(Peer::shield) == Bond::offline)
            face.controls.navigation = false;
        face.controls.playback = ready && !keys.held();
        if (!ready && face.active != Scene::off && !face.warning) {
            hid.status = player == Peer::none ? "No HID target"
                                              : std::string(peerName(player)) +
                                                    (target == Bond::offline ? " disconnected" : " unpaired");
            face.notice = face.controls.navigation && face.pages.followPlayer
                              ? std::string("Keys to ") + name(face.active)
                          : player == Peer::none    ? "No HID target"
                          : target == Bond::offline ? "Reconnect in Bluetooth"
                                                    : "Pair in Bluetooth";
        }
    }
    return hid;
}
} // namespace sim
