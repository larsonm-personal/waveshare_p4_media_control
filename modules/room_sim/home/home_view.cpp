#include "home_view.h"
#include "scenes/scene_tiles.h"
#include <algorithm>

namespace sim {
using av::Millis;
using av::Phase;
using av::Power;
using puck::Scene;

ButtonState buttonState(const SceneRun& run, const denon::Reading& receiver, Millis now) {
    const bool linked = run.connected() && run.outlets;
    return {run.availableReceiver(receiver, now), run.switchRoles(), run.seen(), linked && !run.pending(),
            linked};
}

const char* switchReading(const SceneRun& run, std::size_t slot, Millis now) {
    const auto& readings = run.seen();
    const auto& reading = readings.outlet(slot);
    // The final power guard can need a newer sample even before normal expiry.
    if (reading.expired(now) ||
        (run.status().command.slot == slot && staleSwitch(run.status(), readings, now)))
        return "Stale";
    const auto power = reading.at(now);
    return power == Power::on ? "On" : power == Power::off ? "Off" : "Unknown";
}

static std::string receiverAudio(const denon::Reading& reading) {
    auto summary = reading.zone.listeningMode;
    if (reading.signal && reading.signal->compression)
        summary += std::string("  /  Compression ") + denon::name(*reading.signal->compression);
    if (reading.signal && reading.signal->dynamicVolume)
        summary += std::string("  /  Dynamic Vol ") + denon::name(*reading.signal->dynamicVolume);
    return summary;
}

static void showTransition(puck::Face& face, HomeStatus& d, const SceneRun& run, Millis now) {
    const bool off = run.shuttingDown();
    const auto& step = run.status();
    const auto secondsLeft = (step.remaining + 999) / 1000;
    const std::string device = deviceName(step.command, run.switchRoles());
    const auto group = run.groupLabel(step);
    if (step.command.device == av::Device::tvInput) {
        face.notice = tvIssue(run.seen().activeTvSource(now));
        face.warning = step.phase == Phase::failed;
        face.detail = face.warning ? "Timed out" : "Waiting";
        d.status = face.notice;
        d.note = face.detail + " for " + run.target().equipment.tvInput;
    } else if (step.phase == Phase::finishing) {
        const auto limit = "Up to " + std::to_string(secondsLeft) + " s";
        d.status = "Finishing prior request";
        d.note = device + "   /   " + limit;
        face.notice = off ? device : "Prior request pending";
        if (!face.controls.playback)
            face.detail = off ? limit : device;
    } else if (step.phase == Phase::lead || step.phase == Phase::settling) {
        const bool lead = step.phase == Phase::lead;
        const auto countdown = "in " + std::to_string(secondsLeft) + " s";
        const std::string action = device + (step.command.power == av::Power::on ? " on" : " off");
        d.status = action + " " + countdown;
        d.note = lead ? "Rechecking power guard" : "Receiver settling";
        face.notice = lead && off ? action : d.status;
        if (lead && off)
            face.detail = countdown;
    } else if (step.phase == Phase::skipped) {
        face.warning = true;
        face.notice = d.status = device + " skipped";
        d.note = "Optional switch timed out";
    } else if (step.phase == Phase::failed) {
        d.status = device + " timed out";
        face.notice = off ? device : d.status;
        face.warning = true;
        if (off)
            face.detail = "Timed out";
        d.note = run.blockedAction(step.command, now);
        if (d.note.empty())
            d.note = "Check the device and retry.";
    } else if (step.phase == Phase::missing && step.remaining) {
        face.notice = d.status = "Waiting for " + device;
        d.note = std::to_string(secondsLeft) + " s remaining";
        if (!face.controls.playback)
            face.detail = d.note;
    } else {
        d.status = (step.command.device == av::Device::audio ? "Setting " : "Waiting for ") + device;
        const auto attempt =
            "Attempt " + std::to_string(step.attempt) + " of " + std::to_string(run.maxAttempts());
        const bool missing = step.phase == Phase::missing;
        const bool stale = staleSwitch(step, run.seen(), now);
        const char* reason = stale ? "Stale reading" : missing ? "No reading" : "Checking state";
        d.note = std::to_string(step.attempt) + "/" + std::to_string(run.maxAttempts()) + "  /  " + reason;
        face.warning = missing;
        face.notice = off ? device : missing ? device + " unavailable" : d.status;
        if (off)
            face.detail = missing ? reason : "Waiting";
        else if (!face.controls.playback)
            face.detail = attempt;
    }
    if (!group.empty())
        d.note = group + "  /  " + d.note;
}

HomeStatus showHome(puck::Face& face, const SceneRun& run, const std::vector<SceneTarget>& choices,
                    const denon::Reading& receiver, Millis now, const Buttons& buttons) {
    const auto& readings = run.seen();
    const auto& scene = run.target();
    const auto routed = run.attachedPlayer();
    const auto& player = run.playerReport();
    HomeStatus d;
    const auto avr = readings.receiver.at(now);
    const auto input = readings.input.predates(readings.receiver.since()) ? "" : readings.input.at(now);
    d.hasInput = avr == Power::on && !input.empty();
    d.input = avr == Power::off ? "Standby" : d.hasInput ? input : "Unknown";
    const auto tv = readings.tv.at(now);
    d.tv = tv == Power::on ? "On" : tv == Power::off ? "Standby" : "Unknown";
    const bool idle = run.off(now);
    const bool mapped = run.following() ? routed != Scene::off
                                        : scene.playback != Scene::off && !scene.equipment.input.empty();
    const auto phase = run.status().phase;

    // The panel reuses its face between frames. Keep the page and preferences,
    // but replace every observation that could belong to the previous source.
    face.notice.clear();
    face.warning = false;
    face.canTurnOff = run.connected() && !idle;
    face.scenePending = run.pending();
    face.canRetryOff = run.connected() && run.shuttingDown() && phase == Phase::failed;
    face.controls = run.controls(now);
    face.active = face.controls.playback || face.controls.navigation ? routed : Scene::off;
    if (face.controls.playback) {
        d.playback = puck::name(routed);
        face.source = d.playback;
        face.audio = player.audio;
        face.video = player.video;
        face.detail = player.title;
        face.showPlayback(player.clock, now);
        d.status = face.playing ? "Playing" : "Paused";
    } else {
        face.showPlayback({}, now);
        face.video.clear();
        face.detail.clear();
        face.source = idle ? "Room" : d.input;
        if (avr == Power::unknown)
            d.playback = "Unknown";
        else if (mapped)
            d.playback = "Waiting";

        if (idle)
            face.audio = "Room off";
        else if (!run.connected())
            face.audio = "Disconnected";
        else if (run.following() && !d.hasInput)
            face.audio = "Room state unknown";
        else if (!mapped)
            face.audio = "No player";
        else if (run.following())
            face.audio = "Waiting for player";
        else if (avr == Power::unknown)
            face.audio = "Denon unavailable";
        else
            face.audio = std::string("Switching to ") + puck::name(scene.playback);
        d.status = face.audio;
    }

    const bool confirmed =
        !run.following() && !run.pending() && phase == Phase::ready && (!mapped || face.controls.playback);
    // A trial has a label even though it has no picker tile.
    face.preset = confirmed && face.controls.playback ? scene.label : "";
    showSceneTiles(face, choices, confirmed ? std::string_view(scene.id) : "");

    if (phase != Phase::ready) {
        showTransition(face, d, run, now);
        if (idle)
            face.audio = phase == Phase::failed ? "Shutdown paused" : "Shutting down";
    } else if (!run.connected() && face.view == puck::View::scenes) {
        face.notice = "Offline";
    } else if (idle && !run.roomOff(now)) {
        d.status = face.audio = "Room state unknown";
        face.notice = "Check room";
    } else if (!run.tvRouteMatches(now)) {
        face.notice = tvIssue(readings.activeTvSource(now));
    } else if (mapped && !face.controls.playback && !run.following()) {
        d.playback = "Unknown";
        face.notice = avr == Power::unknown ? "Reading expired" : "Check input";
    } else {
        const auto& tasks = scene.equipment.switches.afterRoute;
        const auto missing = std::find_if(tasks.begin(), tasks.end(), [&](const auto& task) {
            return readings.outlet(task.slot).at(now) == Power::unknown;
        });
        if (missing != tasks.end()) {
            d.note = face.notice = run.switchRoles()[missing->slot].label + " unavailable";
        } else if (d.hasInput && (run.following() || !scene.audio.empty())) {
            d.audioSummary = receiverAudio(receiver);
            const auto unavailable =
                std::find_if(scene.audio.begin(), scene.audio.end(), [&](const auto& setting) {
                    return !denon::matches(receiver, setting.value).has_value();
                });
            if (unavailable != scene.audio.end())
                d.note = face.notice = unavailable->label + " unavailable";
        }
    }
    if (phase == Phase::ready)
        face.warning = !face.notice.empty();
    // Button feedback must not hide receiver readings or turn a confirmation into a warning.
    buttons.show(face, buttonState(run, receiver, now), run.goals, now);
    return d;
}

} // namespace sim
