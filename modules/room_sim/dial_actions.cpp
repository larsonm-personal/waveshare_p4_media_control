#include "dial_actions.h"
#include <ui/navigation.h>
#include <algorithm>

namespace sim {
using namespace puck;

void DialActions::configure(const Settings& settings, const PageBindings& pages, DisplaySave save,
                            Restore restore) const {
    worker.rokuIrReady = true; // The demo records Roku keys without transmitting IR.
    face = {};
    ir = {};
    face.settings = settings;
    face.pages = pages;
    face.displaySave = save;
    face.restore = restore;
    face.hasSwitches = !config.switches.empty();
    face.syncSettings();
}

void DialActions::tick(Power& power, Millis now) const {
    // Follow a new route and open the picker once on confirmed standby.
    const bool wasOff = worker.roomOff(now);
    const auto previous = worker.attachedPlayer();
    worker.tick(devices, now);
    if (face.view == View::keypad &&
        (previous != worker.attachedPlayer() || !worker.controls(now).navigation))
        face.view = View::home;
    if (face.view == View::home && !wasOff && worker.following() && worker.roomOff(now))
        face.view = View::scenes;
    if (face.view != View::keypad)
        face.highlight = Key::none;
    const auto& equipment = worker.seen();
    // A missing reading cannot renew the idle timer forever. The worker
    // still needs explicit off confirmations before it can cut power.
    const bool active =
        worker.pending() || (worker.connected() && devices.inFlight().device != av::Device::none) ||
        equipment.receiver.at(now) == av::Power::on || equipment.tv.at(now) == av::Power::on ||
        std::any_of(equipment.switches.begin(), equipment.switches.end(),
                    [now](const auto& reading) { return reading.at(now) == av::Power::on; });
    power.update(now, active, face.settings);
    const auto* zone = worker.controls(now).volume ? &devices.receiver().zone : nullptr;
    const auto command = level.update(zone, devices.levelAvailable(now), power.screen, now, worker.output);
    if (command)
        devices.setLevel(*command, now, worker.output);
}

void DialActions::saveDisplay(Millis now, const std::function<bool(const Settings&)>& write) const {
    if (face.view != View::settings || face.displaySave == DisplaySave::hidden ||
        face.displaySave == DisplaySave::saved)
        return;
    const bool ok = write(face.settings);
    face.displaySave = ok ? DisplaySave::saved : DisplaySave::failed;
    worker.output.line(now, ok ? "Display settings saved" : "Save display failed");
}

void DialActions::resetGoal(Millis now) const {
    // Reload the plan without changing the equipment or reconnecting the room.
    const bool online = worker.connected();
    auto* outlets = worker.outlets;
    worker = SceneRun(config, worker.output, devices.tvLink() != TvLink::independent);
    worker.outlets = outlets;
    if (outlets)
        outlets->startScene();
    worker.setConnected(online, now);
    level = HomeVolume(config.volume);
    worker.output.line(now, "Restored factory defaults");
}

void DialActions::select(std::size_t index, Millis now) const {
    if (!worker.connected() || index >= config.targets.size())
        return;
    worker.select(config.targets[index], now);
    face.view = worker.shuttingDown() ? View::scenes : View::home;
}

void DialActions::turn(int steps, bool waking, Millis now) const {
    ir.dismiss();
    if (face.restore == Restore::confirm || face.view == View::network)
        return;
    if (face.view == View::switches)
        return switches.scroll(face, config, -steps);
    if (face.smoothList()) {
        face.list.turnSettings(steps);
        return;
    }
    const bool enabled = worker.controls(now).volume;
    if (!waking && !enabled)
        return;
    level.turn(steps, waking, now, worker.output);
    // Show the adjustment when leaving the picker. Keep the remote keypad open.
    if (enabled && face.view == View::scenes)
        face.view = View::home;
}

void DialActions::equipment(Key key, const equipment_button::Button* shortcut, Millis now) const {
    const auto state = buttonState(worker, devices.receiver(), now);
    const auto started = buttons.press(face, key, shortcut, state, worker.goals, now, worker.output);
    if (started == Request::lighting) {
        if (!worker.outlets->activateLighting(worker.goals.lights.pending()))
            worker.goals.lights.finish(LightingButtons::Result::refused, now, worker.output);
    } else if (started == Request::accessory) {
        worker.outlets->startScene(); // Read the switch again before comparing.
    }
}

bool DialActions::press(Key key, Millis now) const {
    ir.dismiss();
    if (face.restore == Restore::confirm) {
        if (key == Key::cancelDefaults || key == Key::back)
            face.restore = Restore::ready;
        return key != Key::confirmDefaults;
    }
    if (face.view == View::choices) {
        if (key == Key::scrollUp || key == Key::scrollDown)
            face.list.scroll(key == Key::scrollUp ? -1 : 1);
        else
            equipment(key, nullptr, now);
        return true;
    }
    if (face.view == View::switches) {
        if (const auto* draft = switches.press(face, config, key)) {
            if (!worker.connected()) {
                face.menu.rows[0].note = "Reconnect to try";
                return true;
            }
            worker.select(draft->target(config), now);
            switches.close(face, View::home);
        }
        return true;
    }
    if (navigationCommand(key)) {
        const auto target = worker.navigation(now);
        if ((face.view == View::home || face.view == View::keypad) && target) {
            if (face.view == View::keypad)
                face.highlight = key;
            worker.output.media(now, target.player, key,
                                target.player == Scene::roku ? "IR recorder" : "Android TV Remote model");
        }
        return true;
    }
    if (face.view == View::keypad)
        face.highlight = key;
    // The desktop draws a snapshot. Check the current route even before its next frame.
    if (key == Key::playerKeypad || key == Key::pageBack)
        face.controls = worker.controls(now);
    if (face.displayKey(key))
        return true;
    switch (key) {
    case Key::equipmentTop:
    case Key::equipmentRight:
    case Key::equipmentBottom:
    case Key::equipmentLeft:
        equipment(key, nullptr, now);
        break;
    case Key::irTop:
    case Key::irRight:
    case Key::irBottom:
    case Key::irLeft:
        ir.press(face, key, now, worker.output);
        break;
    case Key::switches:
        if (face.view == View::settings && face.hasSwitches)
            switches.open(face, config);
        break;
    case Key::off:
        select(0, now);
        break;
    case Key::cancelScene:
        worker.cancel(now);
        break;
    case Key::retryOff:
        if (face.view == View::scenes && worker.shuttingDown())
            worker.retry(now);
        break;
    case Key::scene1:
    case Key::scene2:
    case Key::scene3:
    case Key::scene4:
        select(sceneSlot(key) + 1, now);
        break;
    case Key::restoreDefaults:
        if (face.view == View::settings && face.restore != Restore::hidden)
            face.restore = Restore::confirm;
        break;
    case Key::mute:
        if (worker.controls(now).volume)
            level.toggleMute(now);
        break;
    case Key::play:
    case Key::playOnly:
    case Key::pauseOnly:
    case Key::previous:
    case Key::next: {
        if (!worker.controls(now).playback)
            break;
        if (key != Key::previous && key != Key::next && !changesPlayback(key, worker.playing(now)))
            break;
        const auto player = worker.attachedPlayer();
        worker.output.media(now, player, key);
        devices.player.press(player, key, now);
        break;
    }
    default:
        return false;
    }
    return true;
}
} // namespace sim
