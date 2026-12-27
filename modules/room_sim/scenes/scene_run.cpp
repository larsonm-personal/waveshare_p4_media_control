#include "scene_run.h"
#include <iterator>
#include <algorithm>

namespace sim {
using av::Millis;
using av::Phase;

std::string deviceName(const av::Command& command, const Switches& switches) {
    switch (command.device) {
    case av::Device::audio:
        return command.setting.empty() ? "Denon audio" : command.setting;
    case av::Device::receiver:
        return "Denon";
    case av::Device::tv:
        return "TV";
    case av::Device::input:
        return "Denon input";
    case av::Device::tvInput:
        return "TV input";
    case av::Device::outlet:
        return switches.at(command.slot).label;
    default:
        return "Scene";
    }
}

bool staleSwitch(const av::Decision& step, const av::State& readings, Millis now) {
    if (step.phase != Phase::missing || step.command.device != av::Device::outlet)
        return false;
    // A cached Off can still be within its lifetime but predate the final guard check.
    const auto& reading = readings.outlet(step.command.slot);
    return reading.expired(now) || reading.at(now) != av::Power::unknown;
}

const char* powerName(av::Power value) {
    return value == av::Power::on ? "on" : value == av::Power::off ? "off" : "unknown";
}

// Keep personal route names out of shareable traces.
std::string publicRoute(const std::string& input) {
    if (input.empty())
        return "unknown";
    if (auto source = denon::inputFromName(input))
        return denon::name(*source);
    return "custom input";
}

std::string audioValue(const denon::Command& value) {
    if (auto v = std::get_if<denon::SoundMode>(&value))
        return denon::name(*v);
    if (auto v = std::get_if<denon::Compression>(&value))
        return denon::name(*v);
    if (auto v = std::get_if<denon::DynamicVolume>(&value))
        return denon::name(*v);
    if (auto v = std::get_if<denon::SetDynamicEq>(&value))
        return v->enabled ? "on" : "off";
    if (auto v = std::get_if<denon::SetLoudness>(&value))
        return v->enabled ? "on" : "off";
    return {};
}

static auto audioSetting(const SceneTarget& scene, const std::string& label) {
    return std::find_if(scene.audio.begin(), scene.audio.end(),
                        [&](const auto& setting) { return setting.label == label; });
}

std::string request(const av::Command& cmd, const SceneTarget& target, const Switches& switches) {
    const auto label = deviceName(cmd, switches) + " ";
    if (cmd.device == av::Device::input)
        return label + publicRoute(cmd.input);
    if (cmd.device != av::Device::audio)
        return label + powerName(cmd.power);
    const auto setting = audioSetting(target, cmd.setting);
    return setting == target.audio.end() ? cmd.setting : label + audioValue(setting->value);
}

static av::Policy sceneTiming(av::Policy timing, bool linkedTv) {
    if (linkedTv)
        timing.linkedTv = true;
    return timing;
}

SceneRun::SceneRun(const SceneSet& room, puck::OutputLog log, bool linkedTv)
    : output(std::move(log)), goals(room.timing), policy(sceneTiming(room.timing, linkedTv)),
      switches(room.switches), worker(policy), routes(room) {
    std::transform(room.groups.begin(), room.groups.end(), std::back_inserter(groupLabels),
                   [](const auto& group) { return group.label; });
}

bool SceneRun::changeTvGuard(bool linked) {
    // Keep the last scene and readings. Never reset a running sequence
    // or drop a failed goal's manual retry while changing the test setup.
    if (!canReconfigure())
        return false;
    if (policy.linkedTv != linked) {
        policy.linkedTv = linked;
        worker = av::Sequence(policy);
    }
    return true;
}

void SceneRun::setConnected(bool connected, Millis now) {
    if (online == connected)
        return;
    online = connected;
    if (outlets)
        outlets->startScene();
    output.line(now, online ? "Reconnected. Reading the room." : "Disconnected. Cleared pending requests.");
    if (online) {
        reconnectedAt = now;
        return;
    }
    // Forget the intent, including its retry budget. A write already accepted
    // by the equipment can still land and will be observed after reconnect.
    goals.receiver.cancel(now, output, "Disconnected");
    goals.accessories.cancel(now, output, "Disconnected");
    worker = av::Sequence(policy);
    checking = {};
    running = receiverPending = inputPending = false;
    scene = {};
    branch.clear();
    readings = {};
    routed = puck::Scene::off;
    player = {};
}

void SceneRun::discardEarlierReadings() {
    // A late reply can still be within its normal five-second lifetime.
    auto discard = [&](auto& reading) {
        if (reading.predates(reconnectedAt))
            reading = {};
    };
    discard(readings.receiver);
    discard(readings.tv);
    discard(readings.tvSource);
    discard(readings.input);
    discard(readings.codec);
    for (auto& reading : readings.switches)
        discard(reading);
}

void SceneRun::select(const SceneTarget& target, Millis now) {
    if (!online)
        return;
    // The adapter still reports outstanding writes. Do not carry a failed
    // scene's missing optional audio signal into a different selection.
    if (!running || checking.device == av::Device::audio)
        checking = {};
    scene = target;
    branch.clear();
    routed = puck::Scene::off;
    start(now, false);
}

void SceneRun::cancel(Millis now) {
    if (!running)
        return;
    output.line(now, "Cancelled " + scene.label);
    if (status().phase == Phase::send)
        output.line(now, request(status().command, scene, switches) + " may still take effect.");
    worker = av::Sequence(policy);
    checking = {};
    running = false;
    scene = {};
    branch.clear();
}

const AudioTarget* SceneRun::poll(av::State sample, const denon::Reading& receiver, Millis now) {
    readings = std::move(sample);
    return advance(receiver, {}, false, now);
}

void SceneRun::dispatched(Millis now, const char* channel) {
    checking = status().command;
    sentAt = now;
    report(status(), now, 0, channel);
}

bool SceneRun::retry(Millis now) {
    if (status().phase != Phase::failed)
        return false;
    checking = {};
    start(now, true);
    return true;
}

void SceneRun::start(Millis now, bool manualRetry) {
    const char* event = manualRetry ? "Manual retry of "
                        : running   ? "Replaced pending scene with "
                                    : "Selected ";
    output.line(now, event + scene.label);
    if (outlets)
        outlets->startScene();
    goals.receiver.cancel(now, output, "Scene selected");
    goals.accessories.cancel(now, output, "Scene selected");
    selectedAt = now;
    codecDeadline = 0;
    // Reserve time for a codec observation and one possible audio target.
    worker.start(scene.equipment, now, scene.audio.size() + (scene.codecRule ? 2 : 0));
    running = true;
}

bool currentAudioSource(const av::State& seen, const denon::Reading& receiver, Millis now) {
    return seen.receiver.at(now) == av::Power::on && !seen.input.predates(seen.receiver.since()) &&
           denon::canReadSignal(receiver.zone) &&
           PlayerRoutes::key(receiver.zone.input) == PlayerRoutes::key(seen.input.at(now));
}

// An acknowledgement is not a reading. Ignore late matches from before
// dispatch. Keep cached mismatches so the sequencer can distinguish stale
// telemetry from a transport that is still busy, including optional outlets.
void SceneRun::checkFeedback(const denon::Reading& receiver, Millis now) {
    const auto after = sentAt + 1;
    if (checking.device == av::Device::outlet) {
        const auto& reading = readings.outlet(checking.slot);
        if (reading.predates(after)) {
            if (reading.at(now) == checking.power)
                readings.switches[checking.slot] = {};
            return;
        }
    } else if (checking.device == av::Device::input) {
        if (readings.input.predates(after)) {
            if (readings.input.at(now) == checking.input)
                readings.input = {};
            return;
        }
    } else if (checking.device == av::Device::audio) {
        // Unavailable controls may be skipped before a write. Once sent,
        // require a usable comparison before advancing to another setting.
        if (readings.input.predates(after) || !currentAudioSource(readings, receiver, now))
            return;
        const auto setting = audioSetting(scene, checking.setting);
        if (setting != scene.audio.end() && !denon::matches(receiver, setting->value).has_value())
            return;
    }
    checking = {};
}

av::AudioStep SceneRun::nextAudio(const denon::Reading& receiver, Millis now) {
    using Status = av::AudioStep::Status;
    if (scene.codecRule) {
        const auto& rule = *scene.codecRule;
        if (!codecDeadline)
            codecDeadline = now + policy.timeout;
        const auto choice =
            now > codecDeadline ? CodecChoice{} : chooseCodec(rule, readings, receiver, selectedAt, now);
        if (!choice.matches && now < codecDeadline)
            return {"Denon codec", Status::waiting, codecDeadline - now};
        branch = "Denon codec " + (choice.observed.empty() ? "unknown" : choice.observed) + " (expected " +
                 rule.equals + ") " + choice.describe(rule);
        output.line(now, branch);
        if (!choice.matches && rule.unknown == UnknownCodec::fail)
            return {"Denon codec", Status::failed};
        if (choice.level)
            insertCompression(scene.audio, *choice.level);
        // Only consume the rule in this selection's private copy. Retries see
        // the same concrete target even if the soundtrack changes.
        scene.codecRule.reset();
    }

    if (!scene.audio.empty() && !currentAudioSource(readings, receiver, now))
        return {{}, Status::missing};
    for (const auto& setting : scene.audio) {
        const auto same = denon::matches(receiver, setting.value);
        if (same && !*same)
            return {setting.label};
    }
    return {};
}

const AudioTarget* SceneRun::advance(const denon::Reading& receiver, const av::Command& inFlight,
                                     bool linkedChange, Millis now) {
    if (linkedChange)
        output.line(now,
                    std::string("Observed Denon ") + powerName(readings.receiver.at(now)) + " via HDMI-CEC");
    if (!running)
        return nullptr;

    if (checking.device != av::Device::none)
        checkFeedback(receiver, now);
    const auto& waiting =
        inFlight.device == av::Device::none && checking.device == av::Device::audio ? checking : inFlight;
    const auto previous = status();
    const auto step = worker.pollWithAudio(readings, now, waiting, [&] { return nextAudio(receiver, now); });
    // The same wait can last hundreds of ticks. Only its start belongs in the log.
    running = step.phase != Phase::ready && step.phase != Phase::failed;
    const bool changed = step.phase != previous.phase || step.attempt != previous.attempt ||
                         step.command.device != previous.command.device ||
                         step.command.slot != previous.command.slot;
    if (step.phase != Phase::send && (!running || changed))
        report(step, now, previous.attempt);
    if (step.phase == Phase::ready) {
        for (const auto& setting : scene.audio)
            if (!denon::matches(receiver, setting.value).has_value())
                output.line(now, "Skipped Denon " + setting.label + " (unavailable)");
    }
    if (step.phase != Phase::send || step.command.device != av::Device::audio)
        return nullptr;
    const auto next = audioSetting(scene, step.command.setting);
    return next == scene.audio.end() ? nullptr : &*next;
}

std::string SceneRun::groupLabel(const av::Decision& step) const {
    if (step.phase == Phase::lead && !policy.guard.empty() && policy.guard.front().group < groupLabels.size())
        return groupLabels[policy.guard.front().group];
    if (step.command.device == av::Device::outlet && step.command.group < groupLabels.size())
        return groupLabels[step.command.group];
    return {};
}

std::string SceneRun::blockedAction(const av::Command& cmd, Millis now) const {
    if (cmd.device == av::Device::tvInput)
        return tvIssue(readings.activeTvSource(now));
    if (cmd.device != av::Device::outlet || !cmd.required)
        return {};
    const auto& target = scene.equipment;
    if (target.receiver == av::Goal::off && readings.receiver.at(now) == av::Power::on)
        return "Denon standby blocked";
    if (target.receiver == av::Goal::on && readings.receiver.at(now) == av::Power::off)
        return "Denon startup blocked";
    if (policy.linkedTv && target.tv == av::Goal::off && readings.tv.at(now) == av::Power::on)
        return "Linked TV standby blocked";
    if (policy.linkedTv && target.tv == av::Goal::on && readings.tv.at(now) == av::Power::off)
        return "Linked TV startup blocked";
    return {};
}

void SceneRun::report(const av::Decision& step, Millis now, unsigned previousAttempt, const char* channel) {
    const bool retry = step.attempt > 1 && step.attempt != previousAttempt;
    const auto& cmd = step.command;
    const auto device = deviceName(cmd, switches);
    if (cmd.device == av::Device::audio && scene.codecRule) {
        if (step.phase == Phase::missing)
            output.line(now, "Waiting for a fresh Denon codec reading (up to " +
                                 std::to_string(policy.timeout) + " ms)");
        else if (step.phase == Phase::failed)
            output.line(now, "Stopped. Denon codec timed out");
        return;
    }
    const auto retries = std::to_string(policy.maxAttempts - 1);
    const auto label = groupLabel(step);
    const auto group = label.empty() ? "" : "  [" + label + "]";
    const std::string kind = step.phase == Phase::send ? "Write" : "Read";
    const auto prefix =
        retry ? kind + " retry " + std::to_string(step.attempt - 1) + "/" + retries + "  " : "";
    const auto timeout =
        "  [" + std::to_string(policy.timeout) + " ms timeout" +
        (step.attempt == 1 ? ", " + retries + (policy.maxAttempts == 2 ? " retry" : " retries") : "") + "]";
    switch (step.phase) {
    case Phase::send:
        output.line(now,
                    prefix + "Sent " + request(cmd, scene, switches) + " via " + channel + timeout + group);
        break;
    case Phase::missing: {
        if (cmd.device == av::Device::tvInput) {
            output.line(now, prefix + tvIssue(readings.activeTvSource(now)) + ". Waiting for " +
                                 scene.equipment.tvInput + " (no write)" + timeout);
            break;
        }
        const bool stale = staleSwitch(step, readings, now);
        output.line(now, prefix + "Waiting for " + device + " reading" +
                             (stale ? " (stale, no write)" : " (no write)") + timeout + group);
        break;
    }
    case Phase::skipped:
        output.line(now, "Skipped optional switch " + device + " after " + std::to_string(step.attempt) +
                             (step.attempt == 1 ? " attempt" : " attempts") + group);
        break;
    case Phase::failed: {
        const auto blocked = blockedAction(cmd, now);
        output.line(now, "Stopped. " + device + " timed out" +
                             (step.attempt ? " on attempt " + std::to_string(step.attempt) + "/" +
                                                 std::to_string(policy.maxAttempts)
                                           : "") +
                             (blocked.empty() ? "" : ". " + blocked) + group);
        break;
    }
    case Phase::finishing:
        output.line(now, prefix + "Waiting for earlier " + device + " request to finish" + group);
        break;
    case Phase::lead:
        output.line(now, "Protected switches off. Recheck in " + std::to_string(step.remaining) +
                             " ms before " + request(cmd, scene, switches) + group);
        break;
    case Phase::settling:
        output.line(now, "Waiting " + std::to_string(step.remaining) + " ms for Denon before " +
                             request(cmd, scene, switches) + group);
        break;
    case Phase::ready:
        output.line(now, scene.label + " ready");
        break;
    case Phase::confirming:
        if (retry)
            output.line(now, prefix + "Waiting for " + device + " confirmation" + timeout + group);
        break;
    }
}

std::optional<std::size_t> SceneRun::unconfirmedGuard(const av::State& observed, Millis now) const {
    for (const auto& task : policy.guard)
        if (observed.outlet(task.slot).at(now) != av::Power::off)
            return task.slot;
    return {};
}

bool SceneRun::roomOff(Millis now) const {
    return readings.receiver.at(now) == av::Power::off && readings.tv.at(now) == av::Power::off &&
           !unconfirmedGuard(readings, now);
}

std::string_view SceneRun::homeScene(const SceneSet& room, Millis now) const {
    if (!online || pending() || status().phase != Phase::ready || shuttingDown() || receiverPending ||
        inputPending || !tvRouteMatches(now) || readings.receiver.at(now) != av::Power::on ||
        readings.input.predates(readings.receiver.since()))
        return {};
    const auto input = readings.input.at(now);
    if (following())
        return PlayerRoutes::uniqueScene(room, input);
    if (!scene.equipment.input.empty() &&
        PlayerRoutes::key(input) != PlayerRoutes::key(scene.equipment.input))
        return {};
    return scene.id;
}

puck::Scene SceneRun::route(Millis now) {
    const auto on = readings.receiver.at(now);
    const auto input = readings.input.at(now);
    const bool fresh = !receiverPending && !inputPending && on == av::Power::on &&
                       !readings.input.predates(readings.receiver.since()) && !input.empty();
    const auto& target = scene.equipment;
    const bool inputChanged =
        fresh && !target.input.empty() && PlayerRoutes::key(target.input) != PlayerRoutes::key(input);
    const bool powerChanged = (on == av::Power::off && target.receiver == av::Goal::on) ||
                              (on == av::Power::on && target.receiver == av::Goal::off);
    // A handheld override supersedes a completed choice. A pending switch
    // still owns its route, and a failed one stays available for manual retry.
    if ((inputChanged || powerChanged || !tvRouteMatches(now)) && !running && status().phase == Phase::ready)
        scene = {};
    if (!fresh || !tvRouteMatches(now))
        return puck::Scene::off;
    if (following())
        return routes.lookup(input);
    return inputChanged || target.input.empty() ? puck::Scene::off : scene.playback;
}

puck::Navigation SceneRun::navigation(Millis now) const {
    if (!online || shuttingDown() || receiverPending || inputPending ||
        readings.receiver.at(now) != av::Power::on || readings.tv.at(now) == av::Power::off ||
        !tvRouteMatches(now) || routes.lookup(readings.input.at(now)) != routed)
        return {};
    return puck::navigationFor(routed, player.current(routed, readings, now),
                               routed == puck::Scene::roku && rokuIrReady);
}

puck::Controls SceneRun::controls(Millis now) const {
    const bool volume = !shuttingDown() && !receiverPending && readings.receiver.at(now) == av::Power::on;
    const bool playback = volume && !readings.input.at(now).empty() && tvRouteMatches(now) &&
                          player.current(routed, readings, now);
    return {volume, playback, static_cast<bool>(navigation(now))};
}
} // namespace sim
