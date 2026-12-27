#include "scene_control.h"
#include <scenes/scene_tiles.h>
#include <nlohmann/json.hpp>
#include <algorithm>
#include <iterator>
#include <utility>

namespace live_room {
namespace {
using Json = nlohmann::json;
using namespace av;
using puck::Key;

// The host reports elapsed time since starting each read, including diagnostics.
// Receiving a display frame must never renew a cached value or a guard check.
std::optional<Millis> stamp(const Json& ages, const char* name, Millis now) {
    auto age = ages.value(name, maxAge);
    if (age > now || age >= maxAge)
        return {};
    return now - age;
}

template <class T> void observe(Reading<T>& reading, const T& value, std::optional<Millis> when, Millis now) {
    if (!when || value == T{})
        reading = {};
    else
        reading.record(value, *when, now);
}

Power reportedPower(const Json& device) {
    if (!device.contains("on"))
        return Power::unknown;
    return device.at("on").get<bool>() ? Power::on : Power::off;
}

void readReceiver(State& seen, denon::Reading& receiver, const Json& ages, Millis now) {
    const auto zone = stamp(ages, "denon", now);
    const bool on = receiver.zone.power == denon::Power::on;
    observe(seen.receiver, on ? Power::on : Power::off, zone, now);
    observe(seen.input, sim::PlayerRoutes::key(receiver.zone.input), zone, now);
    const auto signal = stamp(ages, "signal", now);
    observe(seen.codec, receiver.signal ? receiver.signal->codec : "", signal, now);
    // A route can change during the diagnostics request. Wait for another
    // observation before using any of the previous decoder's settings.
    if (receiver.signal && (!signal || *signal < seen.input.since() || *signal < seen.receiver.since()))
        receiver = {};
}

Json request(const Command& cmd, const sim::AudioTarget* audio, const sim::Switches& roles) {
    const auto power = cmd.power == Power::on ? "on" : "off";
    switch (cmd.device) {
    case Device::outlet:
        return {{"device", "home_assistant"},
                {"key", "switch"},
                {"target", roles.at(cmd.slot).id},
                {"value", power}};
    case Device::receiver:
    case Device::tv:
        return {{"device", cmd.device == Device::tv ? "tv" : "denon"}, {"key", "power"}, {"value", power}};
    case Device::input:
        return {{"device", "denon"}, {"key", "input"}, {"input", cmd.input}};
    case Device::audio:
        if (audio) {
            const auto& options = sim::audioOptions;
            const auto found = std::find_if(std::begin(options), std::end(options),
                                            [&](const auto& option) { return audio->label == option.label; });
            if (found != std::end(options))
                return {{"device", "denon"}, {"key", found->key}, {"value", sim::audioValue(audio->value)}};
        }
        break;
    default:
        break;
    }
    throw std::logic_error("Unknown scene setter");
}
} // namespace

void SceneControl::select(Key key, const sim::SceneSet& config, Millis now, const puck::OutputLog& log) {
    if (key == Key::cancelScene) {
        if (pending()) {
            run->cancel(now);
            run.reset();
        }
        return;
    }
    if (key == Key::retryOff && (!run || !run->shuttingDown() || blocked.empty()))
        return;
    const size_t index = key == Key::off || key == Key::retryOff ? 0 : puck::sceneSlot(key) + 1;
    if (pending())
        run->cancel(now);
    ++generation;
    blocked.clear();
    // Treat TV power as potentially linked to receiver power. A selection
    // starts with fresh polls, including a retry of All off.
    run = std::make_unique<sim::SceneRun>(config, log, true);
    run->select(config.targets.at(index), now);
}

void SceneControl::follow(const denon::Reading* receiver, const Json& tv, const Json& shield,
                          const av::State& outlets, Millis now) {
    shieldPower = reportedPower(shield);
    // Confirmation belongs to the observed route. A later manual change
    // must not leave an old check mark or hide All off after a manual wake.
    if (!run || pending() || !blocked.empty())
        return;
    const auto& target = run->target().equipment;
    if ((target.receiver != Goal::leave &&
         (!receiver || (target.receiver == Goal::on) != (receiver->zone.power == denon::Power::on))) ||
        (!target.input.empty() &&
         (!receiver || sim::PlayerRoutes::key(receiver->zone.input) != target.input)) ||
        (target.tv != Goal::leave &&
         (!tv.contains("on") || (target.tv == Goal::on) != tv.at("on").get<bool>()))) {
        run.reset();
        return;
    }
    // A later observation can withdraw All off, never initiate a new write.
    // One-time entry actions are independent of this continuing power guard.
    if (run->shuttingDown()) {
        if (const auto slot = run->unconfirmedGuard(outlets, now)) {
            const auto state = outlets.outlet(*slot).at(now);
            stop(run->switchRoles().at(*slot).label, state == Power::on ? "is on" : "unknown", now);
        }
    }
}

void SceneControl::stop(std::string device, const char* reason, Millis now) {
    problem = std::move(device);
    blocked = problem + " " + reason;
    run->output.line(now, run->target().label + " blocked. " + blocked);
}

void SceneControl::poll(const Json& readings, const Json& sample, const denon::Reading* reading, Millis now,
                        Json& result) {
    auto ages = sample.at("age_ms");
    if (!reading) {
        ages.erase("denon");
        ages.erase("signal");
    }
    auto receiver = reading ? *reading : denon::Reading{};
    auto seen = run->seen();
    readReceiver(seen, receiver, ages, now);
    const auto tv = readings.value("tv", Json::object());
    observe(seen.tv, reportedPower(tv), stamp(ages, "tv", now), now);
    const auto& roles = run->switchRoles();
    seen.switches.resize(roles.size());
    const auto switches = readings.value("home_assistant", Json::object());
    for (size_t i = 0; i < roles.size(); ++i) {
        const auto value = switches.value(roles[i].id, Json::object()).value("state", "");
        const auto state = value == "on" ? Power::on : value == "off" ? Power::off : Power::unknown;
        observe(seen.switches[i], state, stamp(ages, "home_assistant", now), now);
    }

    const auto& target = run->target().equipment;
    if (target.receiver != Goal::leave && !sample.value("denon", false))
        return stop("Denon", "not linked", now);
    if (target.tv != Goal::leave && !sample.value("tv", false))
        return stop("TV", "not linked", now);
    // Do not start a shutdown that needs a TV power adapter we do not have.
    if (target.tv != Goal::leave && seen.tv.at(now) != Power::unknown &&
        (target.tv == Goal::on) != (seen.tv.at(now) == Power::on) && !sample.value("tv_power", false))
        return stop("TV power", "unavailable", now);

    for (const auto* tasks : {&target.switches.before, &target.switches.afterRoute})
        for (const auto& task : *tasks)
            if (task.required && !sample.at("switches").contains(roles[task.slot].id))
                return stop(roles[task.slot].label, "not linked", now);

    const auto* setting = run->poll(std::move(seen), receiver, now);
    const auto& step = run->status();
    const auto& cmd = step.command;
    const auto device = sim::deviceName(cmd, roles);
    if (step.phase == Phase::failed)
        return stop(device, "timed out", now);
    if (step.phase == Phase::ready) {
        finished = now;
        return;
    }
    if (cmd.device == Device::outlet && cmd.required && !sample.at("switches").contains(roles[cmd.slot].id))
        return stop(device, "not linked", now);
    if (step.phase == Phase::send)
        result["scene_action"] = request(cmd, setting, roles);
}

void SceneControl::update(const Json& data, const denon::Reading* receiver, Millis now, Json& result) {
    if (!pending() || data.value("scene_run", 0u) != generation)
        return;
    if (data.value("scene_disconnected", false))
        return stop("Room", "disconnected", now);
    if (data.contains("scene_delivery")) {
        const auto receipt = data.at("scene_delivery").get<std::string>();
        const auto& cmd = run->status().command;
        const auto device = sim::deviceName(cmd, run->switchRoles());
        if (receipt == "unchanged")
            return;
        if (receipt != "sent" && receipt != "uncertain")
            return stop(device, "refused", now);
        run->dispatched(now, cmd.device == Device::outlet ? "Home Assistant"
                             : cmd.device == Device::tv   ? "TV"
                                                          : "Denon HTTP");
        if (receipt == "uncertain")
            run->output.line(now, device + " reply missing. Checking state.");
    } else if (data.contains("scene_poll")) {
        poll(data.at("readings"), data.at("scene_poll"), receiver, now, result);
    }
}

void SceneControl::show(puck::Face& face, const sim::SceneSet& config, Millis now, Json& result) const {
    face.scenePending = pending();
    face.canRetryOff = run && run->shuttingDown() && !blocked.empty();
    face.canTurnOff = !run || !run->shuttingDown();
    if (!run)
        return;
    const auto& target = run->target();
    const auto& step = run->status();
    const bool ready = !pending() && blocked.empty();
    sim::showSceneTiles(face, config.targets, ready ? target.id : "");
    auto& state = result["scene"];
    state = {{"run", generation},
             {"id", target.id},
             {"label", target.label},
             {"state", ready       ? "confirmed"
                       : pending() ? "pending"
                                   : "blocked"}};
    if (ready) {
        // The receiver route can be confirmed while the player is still asleep.
        // Only an explicit power report warrants a wake instruction.
        if (target.playback == puck::Scene::shield && face.active == puck::Scene::shield &&
            shieldPower != Power::on) {
            const auto* hint = shieldPower == Power::off ? "Wake Shield" : "Check Shield";
            state["hint"] = hint;
            if (face.view == puck::View::home && face.notice.empty())
                face.notice = hint;
        } else if (face.view == puck::View::home && now < finished + 2200) {
            face.notice = target.label + " ready";
            result["notice_ms"] = finished + 2200 - now;
        }
        return;
    }
    const auto device = sim::deviceName(step.command, run->switchRoles());
    if (pending()) {
        state["check_ms"] = step.phase == Phase::ready ? 0 : std::min<Millis>(500, config.timing.timeout / 2);
        state["step"] = device;
    } else {
        state["reason"] = blocked;
    }
    if (face.view != puck::View::scenes && face.view != puck::View::home)
        return;
    face.warning = !blocked.empty();
    if (face.view == puck::View::scenes) {
        face.notice = pending() ? device : problem;
        face.detail = pending() ? "Checking" : "Blocked";
        if (pending() && (step.phase == Phase::lead || step.phase == Phase::settling))
            face.detail = "Wait " + std::to_string((step.remaining + 999) / 1000) + " s";
    } else {
        face.notice = blocked.empty() ? "Checking " + device : blocked;
    }
}
} // namespace live_room
