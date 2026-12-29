#include "room.h"
#include "knob.h"
#include "wake.h"
#include <algorithm>
#include <cstdio>
#include <utility>

namespace live_room {
namespace {
constexpr Time staleMs = 8000;
// A Cast position update can change the clock without replacing a
// single control. Require every other field to be identical. No copies of
// dashboards or device documents are needed for this comparison.
bool sameExcept(const Json& a, const Json& b, const char* name) {
    if (!a.is_object() || !b.is_object() || a.size() != b.size() || !a.contains(name) || !b.contains(name))
        return false;
    for (const auto& [key, value] : a.items()) {
        if (key == name)
            continue;
        const auto it = b.find(key);
        if (it == b.end() || value != *it)
            return false;
    }
    return true;
}
bool clockOnly(const Json& a, const Json& b) {
    if (!sameExcept(a, b, "cast"))
        return false;
    const auto& before = a.at("cast");
    const auto& after = b.at("cast");
    return sameExcept(before, after, "playback") &&
           sameExcept(before.at("playback"), after.at("playback"), "position_ms");
}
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
        timing::Span entry("history");
        if (history.size() == 96) {
            history.pop_front();
            ++dropped;
        }
        history.push_back({{"ms", nowMs()}, {"event", key}, {"data", result.at(key)}});
    }
}

bool Room::observe(Time now) {
    timing::Span span("observe");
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
        // A fast zone read cannot extend the lifetime of an old diagnostic.
        if (name == "denon" && values[name].contains("signal")) {
            const auto signalExpiry = sample.signalAt + av::maxAge;
            if (!sample.signalAt || sample.signalAt > now || now >= signalExpiry) {
                values[name].erase("signal");
                values[name]["compression_limit"] = "Wait for a fresh signal";
            } else if (!expireAt || signalExpiry < expireAt) {
                expireAt = signalExpiry;
            }
        }
        if (name == "home_assistant") {
            if (!sample.switches.empty()) {
                const auto& roles = settings.roles().switches;
                for (const auto& item : sample.switches) {
                    if (item.slot >= roles.size())
                        continue;
                    if (item.power == PK_POWER_UNKNOWN || now >= item.started_ms + av::maxAge ||
                        item.source != device.worker.generation()) {
                        values[name][roles[item.slot].id]["state"] = "unavailable";
                        continue;
                    }
                    const auto due = item.started_ms + av::maxAge;
                    if (!expireAt || due < expireAt)
                        expireAt = due;
                }
            }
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
    if (keys != available || !clockOnly(readings, values))
        ++version;
    readings = std::move(values);
    keys = std::move(available);
    return true;
}

Json Room::sceneSample(Time now) const {
    Json result{{"at_ms", now}, {"age_ms", Json::object()}, {"switches", Json::object()}};
    for (const auto& [name, device] : devices) {
        result[name] = device.linked();
        const auto at = device.sample.sampled;
        if (!at || now < at)
            continue;
        result["age_ms"][name] = now - at;
        if (name == "denon" && device.sample.signalAt && device.sample.signalAt <= now)
            result["age_ms"]["signal"] = now - device.sample.signalAt;
        if (name == "home_assistant") {
            result["switches"] = device.config.at("switches");
            auto& stamps = result["switch_times"] = Json::object();
            const auto& roles = settings.roles().switches;
            for (const auto& item : device.sample.switches)
                if (item.slot < roles.size() && item.source == device.worker.generation())
                    stamps[roles[item.slot].id] = item.started_ms;
        }
    }
    return result;
}

void Room::deliver(const Job& job, const Response& reply) {
    timing::mark("delivery");
    const auto& action = job.data;
    const auto name = action.at("device").get<std::string>();
    const auto key = action.at("key").get<std::string>();
    std::string status = reply.delivery;
    if (job.press) {
        const auto event = status == "sent" || status == "confirmed" || status == "unchanged" ? PK_PRESS_SENT
                           : status == "uncertain" ? PK_PRESS_UNCERTAIN
                                                   : PK_PRESS_BLOCKED;
        const auto permit = authorize(job, event);
        if (permit.result == PK_PERMIT_IGNORED)
            return;
        if (permit.result == PK_PERMIT_UNCERTAIN)
            status = "uncertain";
    }
    if (job.scene) {
        if (sceneRun == job.scene) {
            sceneBusy = false;
            pending["scene_run"] = job.scene;
            pending["scene_delivery"] = status == "confirmed" ? "sent" : status;
        }
        return;
    }
    if (job.direct) {
        const bool light = key == "activate_scene";
        if (job.direct != (light ? dial->lightTicket() : dial->directTicket()))
            return;
        pending[light ? "lighting_id" : "direct_id"] = job.direct;
    }
    const bool ir = key == "infrared" || action.contains("destination");
    const auto text = feedback(ir ? "IR" : "API", status);
    if (name == "denon" && level(key)) {
        if (job.level.operation != dial->levelTicket().operation)
            return;
        levelEvidence = reply.evidence;
        if (!levelEvidence.operation) {
            levelEvidence.operation = job.level.operation;
            levelEvidence.receipt = nowMs();
        }
        pending["level_result"] = status;
    } else if (key == "compression" && name == "denon")
        pending["delivery"] = status;
    else if (action.value("routed", false))
        pending["player_result"] = status;
    else if (key == "activate_scene")
        pending["lighting_result"] = status;
    else if (key == "switch" || key == "check")
        pending["accessory"] = status;
    else if (!job.handset)
        record(name + " / " + key + " - " + text);
    if (job.handset)
        pending["handset_result"] = text;
    if (action.contains("origin"))
        pending[job.handset ? "handset_origin" : "player_origin"] = action.at("origin");
    message = reply.error.empty() ? text : reply.error;
}

PkPermit Room::authorize(const Job& job, uint32_t event) {
    const PkPress request{job.press, epochs(job.sources, event != PK_PRESS_REQUEST), job.lane, event};
    return dial->permit(request, nowMs());
}

void Room::send(Json action, bool handset, unsigned scene, unsigned browser) {
    timing::mark("eligible");
    Job job;
    job.op = Op::send;
    job.data = std::move(action);
    job.scene = scene;
    job.handset = handset;
    {
        timing::Span copy("shown");
        job.shown = readings;
    }
    job.issued = nowMs();
    job.expires = job.issued + 2000;
    if (!scene) {
        const auto& key = job.data.at("key");
        const auto& device = job.data.at("device");
        if ((device == "denon" && key == "compression") ||
            (device == "home_assistant" && (key == "check" || key == "switch" || key == "activate_scene"))) {
            job.direct = key == "activate_scene" ? dial->lightTicket() : dial->directTicket();
            if (!job.direct)
                return;
            if (const auto found = devices.find(device.get<std::string>());
                found != devices.end() && key != "activate_scene")
                job.sources[0] = found->second.worker.pin(found->second.sample);
        }
    }
    if (!scene && job.data.at("device") == "denon" && level(job.data.at("key").get<std::string>())) {
        job.level = dial->levelTicket();
        if (!job.level.operation)
            return;
        job.expires = std::min(job.expires, job.level.deadline_ms);
        if (const auto found = devices.find("denon"); found != devices.end()) {
            if (found->second.sample.generation != job.level.source) {
                deliver(job, Response{.error = "Receiver changed."});
                return;
            }
            job.sources[0] = found->second.worker.pin(found->second.sample);
        }
    }
    const bool routed = job.data.value("routed", false);
    if (!scene && !job.level.operation && !job.direct) {
        const auto& name = job.data.at("device");
        const auto pin = [&](size_t index, const char* target) {
            if (const auto it = devices.find(target); it != devices.end() && it->second.linked()) {
                const auto& d = it->second;
                job.sources[index] = d.sample.sampled ? d.worker.pin(d.sample) : d.worker.linkPin();
            }
        };
        if (routed)
            job.sources = routePins(name == "shield");
        else if (name == "denon")
            pin(0, "denon");
        else if (name == "tv")
            pin(1, "tv");
        else if (name == "shield")
            pin(2, "shield");
        if (job.data.contains("destination"))
            pin(3, "home_assistant");
        job.sources[4] = {&controlGeneration, controlGeneration.load()};
        if (browser)
            job.sources[5] = {&wake::browserEpoch, browser};
        job.lane = routed ? PK_LANE_PLAYER : handset ? PK_LANE_HANDSET : PK_LANE_REMOTE;
        const auto ticket = authorize(job, PK_PRESS_REQUEST);
        if (ticket.result != PK_PERMIT_RESERVED) {
            deliver(job, Response{.error = "Key already pending."});
            return;
        }
        job.press = ticket.operation;
        job.expires = std::min(job.expires, ticket.deadline);
    }
    if (routed) {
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
    if (job.press) {
        const auto decision = authorize(job, PK_PRESS_DISPATCH);
        if (decision.result != PK_PERMIT_ALLOWED) {
            if (decision.result == PK_PERMIT_BLOCKED) {
                job.press = 0;
                deliver(job, Response{.error = "The control changed or expired."});
            }
            return;
        }
    }
    timing::mark("dispatch");
    const auto device = job.data.at("device").get<std::string>();
    auto target = devices.find(job.data.contains("destination") ? "home_assistant" : device);
    if (watch && target != devices.end() && device == "home_assistant" && !job.data.contains("destination")) {
        const auto gate = service(target->second, job);
        if (gate == PK_GATE_UNCHANGED || gate == PK_GATE_REFUSE) {
            Response reply;
            if (gate == PK_GATE_UNCHANGED)
                reply.delivery = "unchanged";
            deliver(job, reply);
            return;
        }
        job.op = (gate == PK_GATE_READ && job.scene) ? Op::guard : Op::send;
    }
    if (!watch || target == devices.end() || !target->second.linked() || !target->second.worker.submit(job)) {
        deliver(job, Response{.error = "Device unavailable or busy."});
        return;
    }
    if (job.scene)
        sceneBusy = true;
}
RoutePins Room::routePins(bool shield) const {
    RoutePins pins{};
    auto pin = [&](size_t slot, const char* name) {
        const auto it = devices.find(name);
        if (it != devices.end() && it->second.linked() && it->second.sample.sampled)
            pins[slot] = it->second.worker.pin(it->second.sample);
    };
    pin(0, "denon");
    pin(1, "tv");
    if (shield)
        pin(2, "shield");
    return pins;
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
            if (name == "home_assistant") {
                auto& items = device.sample.switches;
                const auto quality = dial->observeSwitches(items, device.worker.generation(), nowMs());
                for (size_t i = 0; i < items.size(); ++i)
                    items[i].power = i < quality.size() ? quality[i] : PK_POWER_UNKNOWN;
            }
        }
        if (!result)
            continue;
        if (result->job.op == Op::guard) {
            // Only a scene needs a separate preflight here. Direct controls
            // already issued an operation-bound check before the write.
            if (result->job.scene && sceneRun == result->job.scene && sceneBusy) {
                if (result->response.delivery == "checked" && stillCurrent(result->job.sources))
                    dispatch(std::move(result->job));
                else
                    deliver(result->job, Response{});
            }
        } else if (result->job.op == Op::route)
            routed = std::move(*result);
        else if (result->job.op == Op::send)
            deliver(result->job, result->response);
        else
            received(name, *result);
    }
    if ((changed && observe(nowMs())) || pending.contains("level_result") || pending.contains("accessory") ||
        pending.contains("delivery") || pending.contains("scene_delivery"))
        pending["readings"] = readings;
    // Inspect the final snapshot after collecting all devices, including
    // subscription changes received during the receiver's HTTP request.
    if (routed) {
        auto& job = routed->job;
        const bool shield = job.data.at("device") == "shield";
        const auto before = routeSnapshot(job.shown, shield);
        if (sceneRun || !watch || before.is_null() || routed->response.delivery != "checked" ||
            nowMs() >= job.expires || before != routeSnapshot(readings, shield) ||
            !stillCurrent(job.sources)) {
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
    for (auto key : {"page", "navigation", "follow", "row", "revision", "panel_role", "scene"})
        if (result.contains(key))
            next[key] = std::move(result.at(key));
    next["navigationKeys"] = result.value("navigation_keys", Json::array());
    next["castReady"] = result.value("cast_ready", false);
    next["shortcuts"] = !settings.wheel.at("pages").value("shortcuts", Json::array()).empty();
    // A repaint alone cannot invalidate a held control. Reconfiguration,
    // changed permissions, page/list identity and movement do so even
    // when the new labels happen to be identical.
    if (next != frame || result.contains("remote_view") || displayedAssets != settings.revision)
        ++version;
    if (picture != dial->picture() || displayedVersion != version)
        ++published;
    displayedAssets = settings.revision;
    displayedVersion = version;
    picture = dial->picture();
    frame = std::move(next);
}

// The same pass handles the board's GPIO and touch events, a browser gesture,
// a timer, or a completed device transaction. It never waits for a socket.
void Room::advance(Json event, int steps, const std::string* browser) {
    auto now = nowMs();
    event["now"] = now;
    unsigned browserOwner = 0;
    event["api_keys"] = keys;
    event["network"] = network;
    if (frame.contains("panel_role"))
        event["panel_role"] = frame.at("panel_role");
    else if (!event.contains("remote_views"))
        event["remote_views"] = settings.positions();
    const auto receiver = devices.find("denon");
    const bool wait = receiver != devices.end() && receiver->second.worker.busy();
    const auto previous = dial->levelTicket();
    const auto direct = dial->directTicket(), light = dial->lightTicket();
    const auto* observed = receiver != devices.end() ? &receiver->second.sample : nullptr;
    Json result;
    {
        DisplayLock lock;
        // Check and consume under one display acquisition. A completed
        // local tap awaiting processing has priority, just like a held one.
        if (browser) {
            if (dial->localContact() || knob::hasSteps())
                throw Problem{"Puck in use. Try again.", 409};
            if (controlBrowser != *browser) {
                controlBrowser = *browser;
                ++wake::browserEpoch;
            }
            browserOwner = wake::browserEpoch.load();
            // A complete browser command consumes the submitted version,
            // even if Home was already open. Two tabs can share a cookie.
            // Do not repaint merely to publish this control receipt.
            ++version;
            message.clear();
            openForm.clear();
        }
        // Invalidate on takeover and release (including a complete tap
        // between ticks). A stationary finger cannot publish a new frame
        // for every scan. Movement is reflected by render().
        const bool touching = dial->localContact();
        const bool wasHeld = localHeld;
        if (steps || (touching && !localHeld) || event.contains("wheel"))
            ++version;
        auto pins = routePins(true);
        if (const auto assistant = devices.find("home_assistant");
            assistant != devices.end() && assistant->second.linked())
            pins[3] = assistant->second.worker.linkPin();
        pins[4] = {&controlGeneration, controlGeneration.load()};
        dial->touchSources(epochs(pins, true));
        if (steps)
            dial->turn(steps);
        dial->levelInput(observed ? observed->sampled : 0, observed ? observed->received : 0,
                         event.contains("level_result") ? &levelEvidence : nullptr,
                         observed ? observed->generation : 0, observed ? observed->signalAt : 0);
        {
            timing::Span decision("decision");
            result = dial->update(event, wait || event.contains("level_result"));
            if (result.contains("action"))
                dial->stamp(result.at("action"), result.contains("handset_press"));
        }
        if (localHeld && !dial->localContact())
            ++version;
        localHeld = dial->localContact();
        // A local press can change only the contact ring, leaving the
        // shared picture intact. Pace ongoing motion at the normal rate.
        if (touching && (!wasHeld || !localHeld) && refreshTimer)
            lv_timer_ready(refreshTimer);
        password.update(dial->loginSlot(), settings.saved, now);
        wake::displayPending = dial->hasInput();
    }
    if (previous.operation && previous.operation != dial->levelTicket().operation &&
        receiver != devices.end())
        receiver->second.worker.revoke(previous.operation);
    if (direct && direct != dial->directTicket()) {
        retryAt = 0;
        for (auto& item : devices)
            item.second.worker.withdraw(direct, 0);
    }
    if (light && light != dial->lightTicket())
        devices.at("home_assistant").worker.withdraw(light, 0);
    if (result.value("restore", false)) {
        try {
            settings.restore();
            settings.assistantFiles(true);
            for (const auto& [name, device] : devices)
                bind(name);
            cancelAttempt();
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
        pairing(result.at("pair"), browser != nullptr);
    if (result.contains("remote_view")) {
        settings.remember(result.at("panel_role").get<std::string>(), result.at("remote_view"));
        flushAt = now + 750;
    }
    if (result.contains("display") || result.contains("shortcuts") || event.contains("follow")) {
        try {
            remember(result, event.contains("follow"));
        } catch (const std::exception&) {
            // The dial applied a tentative local edit. Restore the approved
            // wheel on the next pass without unwinding through the RTOS task.
            ++editorGeneration;
            ++controlGeneration;
            pending["wheel"] = settings.wheel;
            pending["readings"] = readings;
            // Keep subsequent detents in the settings list. A failed
            // write must never reinterpret a scroll as a volume request.
            if (result.contains("display") || result.contains("shortcuts"))
                pending["page"] = "settings";
            pending["settings_failed"] = true;
            message = "Settings not saved. Check storage.";
            record(message);
            return;
        }
    }
    if (result.contains("action")) {
        send(std::move(result.at("action")), result.contains("handset_press"), 0, browserOwner);
    }
    if (result.contains("stop_turns"))
        message = "Check the volume limit and receiver state.";
    if (result.contains("notice_ms"))
        noticeAt = now + result.at("notice_ms").get<Time>();
    retryAt = result.contains("check_ms") ? now + result.at("check_ms").get<Time>() : 0;
    const auto scene = result.value("scene", Json::object());
    const unsigned run = scene.value("state", "") == "pending" ? scene.at("run").get<unsigned>() : 0;
    if (run && !castRoute.is_null()) {
        watchCast(false);
        castMessage = "Cast stopped for a scene change.";
        pending["readings"] = readings;
    }
    if (run != sceneRun) {
        ++controlGeneration;
        if (sceneRun)
            for (auto& item : devices)
                item.second.worker.withdraw(0, sceneRun);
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
    timing::mark("present", static_cast<uint32_t>(picture));
}
unsigned Room::nextDelay() const {
    const auto now = nowMs();
    Time next = now + 250; // Also check maintenance, lease changes and liveness.
    const auto consider = [&next](Time at) {
        if (at && at < next)
            next = at;
    };
    consider(noticeAt);
    consider(retryAt);
    consider(flushAt);
    consider(expireAt);
    consider(setupUntil);
    consider(password.wakeAt());
    consider(capture.deadline());
    if (const auto ticket = dial->levelTicket(); ticket.operation)
        consider(ticket.deadline_ms);
    if (sceneRun && !sceneBusy)
        consider(sceneAt);
    if (attempt && !attempt->complete)
        consider(attempt->deadline);
#ifdef PUCK_BOARD_RELEASE
    consider(nextNetworkCheck);
#endif
    if (!pending.empty())
        return 1;
    return next > now ? static_cast<unsigned>(next - now) : 1;
}

unsigned Room::tick() {
    timing::Span span("tick");
    std::lock_guard guard(owner);
    span.acquired();
#ifdef PUCK_BOARD_RELEASE
    if (maintenanceInput())
        return 20;
#endif
    const auto now = nowMs();
    if (setupUntil && now >= setupUntil)
        endSetup();
    collect(now);
    capture.tick(nowMs());
    if (attempt && !attempt->complete && attempt->deadline <= now)
        expireAttempt();
    if (flushAt && now >= flushAt) {
        timing::Span flush("save");
        settings.flush();
        flushAt = 0;
    }
    if (noticeAt && now >= noticeAt) {
        noticeAt = 0;
        pending["readings"] = readings;
    }
    if (retryAt && now >= retryAt) {
        retryAt = 0;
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
    if (steps)
        timing::mark("turn", static_cast<uint32_t>(steps));
    // Input, observations and timers share a presentation. A browser
    // only consumes the latest committed version when it asks.
    if (!steps && pending.empty() && !dial->levelDue(now)) {
        const auto expiry = password.wakeAt();
        if (!wake::displayPending && (!expiry || now < expiry))
            return nextDelay();
        DisplayLock lock;
        if (password.due(now))
            password.update(dial->loginSlot(), settings.saved, now);
        if (!dial->hasInput()) {
            wake::displayPending = false;
            return nextDelay();
        }
    }
    advance(std::exchange(pending, Json::object()), steps);
    return nextDelay();
}
} // namespace live_room
