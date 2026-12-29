#include "scene_control.h"
#include "scene_report.h"
#include <scenes/scene_planner.h>
#include <scenes/scene_tiles.h>
#include <nlohmann/json.hpp>
#include <algorithm>
#include <iterator>
#include <utility>

namespace live_room {
// webOS resolves the foreground app against its own input table. Never
// derive a port from the app name, title or user-editable HDMI label.
av::TvSource tvSource(const nlohmann::json& tv) {
    if (!tv.value("on", false) || tv.value("stale", false))
        return {};
    const auto id = tv.find("input_id");
    if (id != tv.end() && id->is_string() && !id->get_ref<const std::string&>().empty())
        return {id->get<std::string>(), false};
    const auto app = tv.find("app_id");
    return {{}, app != tv.end() && app->is_string() && !app->get_ref<const std::string&>().empty()};
}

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
    if (receiver.signal && (!signal || *signal < seen.input.since() || *signal < seen.receiver.since())) {
        receiver.signal.reset();
        seen.codec = {};
    }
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

std::string_view SceneControl::homeScene(std::string_view observed) const {
    if (!run)
        return observed;
    if (pending() || !blocked.empty() || run->shuttingDown())
        return {};
    return run->target().id;
}

void SceneControl::select(puck::abi::Session& owner, Key key, const sim::SceneSet& config, Millis now,
                          const puck::OutputLog& log) {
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
    if (pending() && selectedSlot == index)
        return; // A repeated tap cannot refund attempts or renew the deadline.
    if (pending())
        run->cancel(now);
    ++generation;
    selectedSlot = index;
    blocked.clear();
    // Treat TV power as potentially linked to receiver power. A selection
    // starts with fresh polls, including a retry of All off.
    run = std::make_unique<sim::SceneHost>(config, log, true, std::make_unique<sim::ScenePlanner>(owner));
    run->select(config.targets.at(index), now);
}

void SceneControl::follow(const denon::Reading* receiver, const Json& tv, const Json& shield,
                          const av::TvSource& source, const av::State& outlets, Millis now, Json& result) {
    shieldPower = reportedPower(shield);
    // Confirmation belongs to the observed route. A later manual change
    // must not leave an old check mark or hide All off after a manual wake.
    if (!run || pending() || !blocked.empty())
        return;
    const auto& target = run->target().equipment;
    const auto withdraw = [&](const char* subject, const char* observed) {
        result["scene_change"] = {{"subject", subject}, {"observed", observed}};
        run.reset();
    };
    if (target.receiver != Goal::leave) {
        if (!receiver)
            return withdraw("denon", "unknown");
        const bool on = receiver->zone.power == denon::Power::on;
        if ((target.receiver == Goal::on) != on)
            return withdraw("denon", on ? "on" : "off");
    }
    if (!target.input.empty()) {
        const auto input = receiver ? sim::PlayerRoutes::key(receiver->zone.input) : "";
        if (input != target.input)
            return withdraw("denon_input", input.empty() ? "unknown" : "different");
    }
    if (!target.tvInput.empty() && target.tvInput != source.input)
        return withdraw("tv_input", source.app ? "app" : source.input.empty() ? "unknown" : "different");
    if (target.tv != Goal::leave) {
        const auto power = reportedPower(tv);
        if (power == Power::unknown || (target.tv == Goal::on) != (power == Power::on))
            return withdraw("tv", sim::powerName(power));
    }
    // A later observation can withdraw All off, never initiate a new write.
    // One-time entry actions are independent of this continuing power guard.
    if (run->shuttingDown()) {
        if (const auto slot = run->unconfirmedGuard(outlets, now)) {
            const auto state = outlets.outlet(*slot).at(now);
            result["scene_change"] = {
                {"subject", "switch"}, {"switch", *slot + 1}, {"observed", sim::powerName(state)}};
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
    // An owner delayed before entering the dial must not rebase a poll on
    // its later clock. Saturate rather than wrapping a malformed age.
    const auto at = sample.value("at_ms", now);
    const auto waited = at <= now ? now - at : maxAge;
    for (auto& age : ages)
        age = std::min(age.get<Millis>(), maxAge) + std::min(waited, maxAge);
    if (!reading) {
        ages.erase("denon");
        ages.erase("signal");
    }
    auto receiver = reading ? *reading : denon::Reading{};
    auto seen = run->seen();
    readReceiver(seen, receiver, ages, now);
    const auto tv = readings.value("tv", Json::object());
    const auto tvStamp = stamp(ages, "tv", now);
    observe(seen.tv, reportedPower(tv), tvStamp, now);
    if (tvStamp)
        seen.tvSource.record(tvSource(tv), *tvStamp, now);
    else
        seen.tvSource = {};
    const auto& roles = run->switchRoles();
    seen.switches.resize(roles.size());
    const auto switches = readings.value("home_assistant", Json::object());
    for (size_t i = 0; i < roles.size(); ++i) {
        const auto value = switches.value(roles[i].id, Json::object()).value("state", "");
        const auto state = value == "on" ? Power::on : value == "off" ? Power::off : Power::unknown;
        auto when = stamp(ages, "home_assistant", now);
        if (sample.contains("switch_times")) {
            const auto& stamps = sample.at("switch_times");
            const auto start = stamps.value(roles[i].id, Millis{});
            when =
                start && start <= now && now - start < maxAge ? std::optional<Millis>(start) : std::nullopt;
        }
        observe(seen.switches[i], state, when, now);
    }

    const auto& target = run->target().equipment;
    auto& trace = result["scene_sample"];
    const auto unlinked = [&](const char* subject, const std::string& label, size_t slot = 0) {
        trace = sceneSample(seen, target, shieldPower, now);
        trace["phase"] = "unlinked";
        trace["subject"] = subject;
        if (slot)
            trace["switch"] = slot;
        stop(label, "not linked", now);
    };
    if (target.receiver != Goal::leave && !sample.value("denon", false))
        return unlinked("denon", "Denon");
    if ((target.tv != Goal::leave || !target.tvInput.empty()) && !sample.value("tv", false))
        return unlinked("tv", "TV");
    // Do not start a shutdown that needs a TV power adapter we do not have.
    if (target.tv != Goal::leave && seen.tv.at(now) != Power::unknown &&
        (target.tv == Goal::on) != (seen.tv.at(now) == Power::on) && !sample.value("tv_power", false)) {
        trace = sceneSample(seen, target, shieldPower, now);
        trace["phase"] = "unavailable";
        trace["subject"] = "tv";
        return stop("TV power", "unavailable", now);
    }

    for (const auto* tasks : {&target.switches.before, &target.switches.afterRoute})
        for (const auto& task : *tasks)
            if (task.required && !sample.at("switches").contains(roles[task.slot].id))
                return unlinked("switch", roles[task.slot].label, task.slot + 1);

    const auto* setting = run->poll(std::move(seen), receiver, now);
    trace = sceneDecision(*run, shieldPower, now);
    if (ages.contains("signal")) {
        trace["signal_age_ms"] = ages["signal"];
        if (!receiver.signal)
            trace["signal_guard"] = "expired or older than current input";
    }
    const auto& step = run->status();
    const auto& cmd = step.command;
    const auto device = sim::deviceName(cmd, roles);
    if (step.phase == Phase::failed) {
        if (cmd.device == Device::tvInput)
            return stop(sim::tvIssue(run->seen().activeTvSource(now)), "(timed out)", now);
        return stop(device, "timed out", now);
    }
    if (step.phase == Phase::ready) {
        finished = now;
        return;
    }
    if (cmd.device == Device::outlet && cmd.required && !sample.at("switches").contains(roles[cmd.slot].id)) {
        trace["phase"] = "unlinked";
        return stop(device, "not linked", now);
    }
    if (step.phase == Phase::send) {
        auto action = request(cmd, setting, roles);
        if (cmd.device == Device::audio)
            trace["setting"] = action.at("key");
        result["scene_action"] = std::move(action);
    }
}

void SceneControl::update(const Json& data, const denon::Reading* receiver, Millis now, Json& result) {
    if (!pending() || data.value("scene_run", 0u) != generation)
        return;
    if (data.value("scene_disconnected", false)) {
        result["scene_disconnected"] = true;
        return stop("Room", "disconnected", now);
    }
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
             {"slot", selectedSlot},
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
    if (step.command.device == Device::tvInput && (pending() || step.phase == Phase::failed)) {
        const auto issue = sim::tvIssue(run->seen().activeTvSource(now));
        state["hint"] = std::string(issue) + ". Expected " + target.equipment.tvInput;
        if (face.view == puck::View::home || face.view == puck::View::scenes) {
            face.warning = !pending();
            face.notice = issue;
            face.detail = pending() ? "Waiting" : "Timed out";
        }
        return;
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
