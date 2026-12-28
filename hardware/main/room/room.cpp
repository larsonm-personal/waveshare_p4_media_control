#include "room.h"
#include "knob.h"
#include <cstdio>
#include <utility>

namespace live_room {
namespace {
constexpr Time staleMs = 8000;
bool level(const std::string& key) {
    return key == "volume" || key == "mute" || key == "level_read";
}
std::string feedback(const std::string& transport, const std::string& delivery) {
    if (delivery == "unchanged")
        return "Already set";
    if (delivery == "blocked")
        return transport + " unavailable";
    if (delivery == "read")
        return "Checking level";
    return transport + " " + delivery;
}
} // namespace
void Room::record(std::string line) {
    std::printf("OUTPUT %s\n", line.c_str());
    output.push_back(std::move(line));
    if (output.size() > 32)
        output.pop_front();
}
void Room::trace(const Json& result) {
    for (auto key : {"scene_sample", "scene_change", "scene_action"}) {
        if (!result.contains(key))
            continue;
        if (history.size() == 96) {
            history.pop_front();
            ++dropped;
        }
        history.push_back({{"ms", nowMs()}, {"event", key}, {"data", result.at(key)}});
    }
}

bool Room::observe(Time now) {
    expireAt = 0;
    auto values = Json::object();
    Json available{{"receiver", Json::array()},
                   {"tv", Json::array()},
                   {"shield", Json::array()},
                   {"disc", Json::array()},
                   {"tv_inputs", Json::array()}};
    for (const auto& [name, device] : devices) {
        if (!device.linked() || !device.sample.sampled)
            continue;
        const auto& sample = device.sample;
        if (!watch || now > sample.sampled + staleMs) {
            values[name] = {{"stale", true}};
            continue;
        }
        const auto expiry = sample.sampled + staleMs + 1;
        if (!expireAt || expiry < expireAt)
            expireAt = expiry;
        values[name] = sample.value;
        if (name == "home_assistant") {
            values["lighting_scenes"] = sample.keys;
            values["ir_ready"] = true;
        } else if (name != "cast")
            available[name == "denon" ? "receiver" : name] = sample.keys;
        if (name == "tv" && sample.value.value("on", false)) {
            for (const auto& item : sample.inputs.items())
                available["tv_inputs"].push_back(item.key());
        }
    }
    checkCast(values);
    if (readings == values && keys == available)
        return false;
    readings = std::move(values);
    keys = std::move(available);
    ++version;
    return true;
}

Json Room::sceneSample(Time now) const {
    Json result{{"age_ms", Json::object()}, {"switches", Json::object()}};
    for (const auto& [name, device] : devices) {
        result[name] = device.linked();
        const auto at = device.sample.sampled;
        if (!at || now < at)
            continue;
        result["age_ms"][name] = now - at;
        if (name == "denon" && device.sample.value.contains("signal"))
            result["age_ms"]["signal"] = now - at;
        if (name == "home_assistant")
            result["switches"] = device.config.at("switches");
    }
    return result;
}

void Room::deliver(const Job& job, const Response& reply) {
    const auto& action = job.data;
    const auto name = action.at("device").get<std::string>();
    const auto key = action.at("key").get<std::string>();
    const auto& status = reply.delivery;
    if (job.scene) {
        if (sceneRun == job.scene) {
            sceneBusy = false;
            pending["scene_run"] = job.scene;
            pending["scene_delivery"] = status == "confirmed" ? "sent" : status;
        }
        return;
    }
    const bool ir = key == "infrared" || action.contains("destination");
    const auto text = feedback(ir ? "IR" : "API", status);
    if (job.handset)
        pending["handset_result"] = text;
    if (name == "denon" && level(key))
        pending["level_result"] = status;
    else if (key == "compression")
        pending["delivery"] = status;
    else if (action.value("routed", false))
        pending["player_result"] = status;
    else if (key == "activate_scene")
        pending["lighting_result"] = status;
    else if (key == "switch" || key == "check")
        pending["accessory"] = status;
    else if (!job.handset)
        record(name + " / " + key + " - " + text);
    message = reply.error.empty() ? text : reply.error;
}

void Room::send(Json action, bool handset, unsigned scene) {
    Job job;
    job.op = Op::send;
    job.data = std::move(action);
    job.scene = scene;
    job.handset = handset;
    job.shown = readings;
    job.expires = nowMs() + 2000;
    if (job.data.value("routed", false)) {
        // A key on the shared keypad follows the active receiver input.
        // Check it on the receiver task. A full handset names its own target.
        job.op = Op::route;
        if (!watch || !devices.at("denon").linked() || !devices.at("denon").worker.submit(job))
            deliver(job, Response{.error = "Wait for the receiver."});
        return;
    }
    dispatch(std::move(job));
}
void Room::dispatch(Job job) {
    const auto device = job.data.at("device").get<std::string>();
    auto target = devices.find(job.data.contains("destination") ? "home_assistant" : device);
    if (!watch || target == devices.end() || !target->second.linked() || !target->second.worker.submit(job)) {
        deliver(job, Response{.error = "Device unavailable or busy."});
        return;
    }
    if (job.scene)
        sceneBusy = true;
}
// The TV input and Android TV app can both change without the receiver
// moving. A previous player's progress must never follow the next source.
Json Room::routeSnapshot(const Json& values, bool shield) {
    Json result;
    for (const char* name : {"denon", "shield", "tv"}) {
        if (std::string_view(name) == "shield" && !shield)
            continue;
        const auto it = values.find(name);
        if (it == values.end()) {
            if (std::string_view(name) == "tv")
                continue;
            return {};
        }
        for (const char* field : {"input", "input_id", "app_id", "revision", "on", "stale", "error"})
            if (it->contains(field))
                result[name][field] = it->at(field);
    }
    return result;
}

void Room::collect(Time now) {
    std::optional<Completion> routed;
    bool changed = expireAt && now >= expireAt;
    for (auto& [name, device] : devices) {
        std::optional<Completion> result;
        const auto last = device.sample.sampled;
        if (device.worker.read(device.sample, result)) {
            changed = true;
            if (name == "denon" && last != device.sample.sampled)
                capture.observe(device.sample, nowMs());
        }
        if (!result)
            continue;
        if (result->job.op == Op::route)
            routed = std::move(*result);
        else if (result->job.op == Op::send)
            deliver(result->job, result->response);
        else
            received(name, *result);
    }
    if ((changed && observe(now)) || pending.contains("level_result") || pending.contains("accessory") ||
        pending.contains("delivery") || pending.contains("scene_delivery"))
        pending["readings"] = readings;
    // Inspect the final snapshot after collecting all devices, including
    // subscription changes received during the receiver's HTTP request.
    if (routed) {
        auto& job = routed->job;
        const bool shield = job.data.at("device") == "shield";
        const auto before = routeSnapshot(job.shown, shield);
        if (sceneRun || !watch || before.is_null() || routed->response.delivery != "checked" ||
            now >= job.expires || before != routeSnapshot(readings, shield)) {
            deliver(job, Response{.error = "Player changed or unavailable."});
        } else {
            job.op = Op::send;
            dispatch(std::move(job));
        }
    }
}

void Room::render(Json& result) {
    for (const auto& line : result.value("output", Json::array())) {
        output.push_back(line.get<std::string>());
        if (output.size() > 32)
            output.pop_front();
    }
    if (result.contains("feedback"))
        message = result.at("feedback").get<std::string>();
    Json next;
    for (auto key : {"page", "commands", "navigation", "follow", "row", "revision", "panel_role", "scene"})
        if (result.contains(key))
            next[key] = std::move(result.at(key));
    next["navigationKeys"] = result.value("navigation_keys", Json::array());
    next["castReady"] = result.value("cast_ready", false);
    next["shortcuts"] = !settings.wheel.at("pages").value("shortcuts", Json::array()).empty();
    if (next != frame)
        ++version;
    frame = std::move(next);
}

// The same pass handles the board's GPIO and touch events, a browser gesture,
// a timer, or a completed device transaction. It never waits for a socket.
void Room::advance(Json event, int steps) {
    auto now = nowMs();
    event["now"] = now;
    event["api_keys"] = keys;
    event["network"] = network;
    if (frame.contains("panel_role"))
        event["panel_role"] = frame.at("panel_role");
    else if (!event.contains("remote_views"))
        event["remote_views"] = settings.positions();
    const bool wait = devices.contains("denon") && devices.at("denon").worker.busy();
    Json result;
    {
        DisplayLock lock;
        if (steps)
            dial->turn(steps);
        result = dial->exchange(event, wait || event.contains("level_result"));
        password.update(dial->loginSlot(), settings.saved, now);
    }
    if (result.value("restore", false)) {
        try {
            settings.restore();
            settings.assistantFiles(true);
            for (const auto& [name, device] : devices)
                bind(name);
            attempt.reset();
            enrollment.reset();
            pending = Json::object();
            sceneRun = 0;
            sceneBusy = false;
            noticeAt = retryAt = sceneAt = 0;
            observe(now);
            configure();
            record("Factory pages and room settings restored. Pairings kept.");
            return;
        } catch (const std::exception&) {
            record("Could not restore defaults.");
            pending["restore_failed"] = true;
        }
    }
    if (result.contains("pair"))
        pairing(result.at("pair"));
    if (result.contains("remote_view")) {
        settings.remember(result.at("panel_role").get<std::string>(), result.at("remote_view"));
        flushAt = now + 750;
    }
    if (result.contains("display") || result.contains("shortcuts") || event.contains("follow"))
        remember(result, event.contains("follow"));
    if (result.contains("action"))
        send(std::move(result.at("action")), result.contains("handset_press"));
    if (result.contains("stop_turns"))
        message = "Check the volume limit and receiver state.";
    if (result.contains("notice_ms"))
        noticeAt = now + result.at("notice_ms").get<Time>();
    if (result.contains("check_ms")) {
        if (!retryAt)
            retryAt = now + result.at("check_ms").get<Time>();
        recheck = result.value("recheck", Json{});
    } else
        retryAt = 0;
    const auto scene = result.value("scene", Json::object());
    const unsigned run = scene.value("state", "") == "pending" ? scene.at("run").get<unsigned>() : 0;
    if (run && !castRoute.is_null()) {
        watchCast(false);
        castMessage = "Cast stopped for a scene change.";
        pending["readings"] = readings;
    }
    if (run != sceneRun) {
        sceneAt = 0;
        sceneBusy = false;
        sceneRun = run;
    }
    trace(result);
    if (sceneRun) {
        if (result.contains("scene_action"))
            send(result.at("scene_action"), false, sceneRun);
        if (!sceneAt)
            sceneAt = now + scene.value("check_ms", 250u);
    }
    render(result);
}
void Room::tick() {
    std::lock_guard guard(owner);
#ifdef PUCK_BOARD_RELEASE
    if (maintenanceInput())
        return;
#endif
    const auto now = nowMs();
    if (setupUntil && now >= setupUntil)
        endSetup();
    collect(now);
    capture.tick(nowMs());
    if (attempt && !attempt->complete && attempt->deadline < now) {
        bind(attempt->device);
        attempt->error = "Pairing timed out.";
        attempt->complete = true;
    }
    if (flushAt && now >= flushAt) {
        settings.flush();
        flushAt = 0;
    }
    if (noticeAt && now >= noticeAt) {
        noticeAt = 0;
        pending["readings"] = readings;
    }
    if (retryAt && now >= retryAt) {
        retryAt = 0;
        if (recheck.is_object())
            send(recheck, false);
        else
            pending["retry"] = true;
    }
    if (sceneRun && !sceneBusy && now >= sceneAt && !pending.contains("scene_delivery")) {
        sceneAt = 0;
        pending["scene_run"] = sceneRun;
        if (watch) {
            pending["scene_poll"] = sceneSample(now);
            pending["readings"] = readings;
        } else
            pending["scene_disconnected"] = true;
    }
    const int steps = knob::takeSteps();
    // LVGL already draws touch feedback. Compose one shared frame when
    // input, a device, or a timer actually changes the page.
    if (!steps && pending.empty()) {
        DisplayLock lock;
        if (password.due(now))
            password.update(dial->loginSlot(), settings.saved, now);
        if (!dial->hasInput())
            return;
    }
    advance(std::exchange(pending, Json::object()), steps);
}
} // namespace live_room
