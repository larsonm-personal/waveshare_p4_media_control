#include "room.h"
#include <algorithm>
#include <utility>

namespace sim {
struct Sample { const char* audio; const char* video; int seconds; };
static Sample sample(Scene scene) {
    switch (scene) {
    case Scene::disc: return {"DTS-HD MA", "2160p  /  HDR10", 6730};
    case Scene::shield: return {"Dolby Atmos", "2160p  /  Dolby Vision", 5460};
    case Scene::roku: return {"Dolby Digital +", "1080p  /  SDR", 2580};
    case Scene::phone: return {"Stereo", "", 236};
    default: return {"", "", 0};
    }
}
static const char* songs[] = {"Night Train", "Blue Hour", "Old Town"};

Room::Room(Config c) : config(std::move(c)), worker(config.timing),
                       devices(config.forScene(config.initial).equipment) {
    select(config.initial, 0);
    update(0);
    playback.position = playback.duration * 3 / 8;
}

void Room::select(Scene scene, Millis now) {
    devices.cancel();
    target = scene;
    const auto& desired = config.forScene(scene);
    worker.start(desired.equipment, now, desired.audio.size());
    menu = scene == Scene::off;
}

bool Room::routeConfirmed(Millis now) const {
    const auto& input = config.forScene(target).equipment.input;
    return !input.empty() && equipment.receiver.at(now) == av::Power::on &&
           !equipment.input.predates(equipment.receiver.since()) && equipment.input.at(now) == input;
}

puck::Controls Room::controls(Millis now) const {
    return {canTurnOff() && equipment.receiver.at(now) == av::Power::on,
            player() != Scene::off && player() == attached && routeConfirmed(now)};
}

void Room::update(Millis now) {
    devices.read(equipment, now);
    // Keep the old clock private during a switch. Cancelling before the input
    // changes can then resume that player without a spurious track restart.
    if (player() == Scene::off || equipment.receiver.at(now) == av::Power::off) {
        attached = Scene::off;
    } else if (routeConfirmed(now) && attached != player()) {
        attached = player();
        track = 0;
        playback = {0, sample(attached).seconds * 1000ULL, now, true};
    }
    const auto& audio = config.forScene(target).audio;
    auto next = std::find_if(audio.begin(), audio.end(), [&](const AudioTarget& setting) {
        const auto same = denon::matches(receiver(), setting.value);
        return same && !*same; // Skip unsupported controls.
    });
    const auto step = worker.poll(equipment, now, next == audio.end() ? "" : next->label);
    if (step.phase == av::Phase::send) {
        if (step.command.device == av::Device::audio)
            devices.submitAudio(step.command, next->value, now);
        else
            devices.submit(step.command, now);
    }
    if (step.phase == av::Phase::failed) devices.cancel();
    const bool active = step.phase != av::Phase::ready ||
        equipment.receiver.at(now) != av::Power::off || equipment.tv.at(now) != av::Power::off ||
        equipment.subA.at(now) != av::Power::off || equipment.subB.at(now) != av::Power::off;
    power.update(now, active, config.policy);
}

void Room::cyclePlug(Millis now) {
    devices.cyclePlug();
    update(now);
}

void Room::retry(Millis now) {
    if (worker.status().phase != av::Phase::failed) return;
    const auto& desired = config.forScene(target);
    worker.start(desired.equipment, now, desired.audio.size());
    update(now);
}

std::string deviceName(const av::Command& command) {
    switch (command.device) {
    case av::Device::audio: return command.setting;
    case av::Device::receiver: return "Denon";
    case av::Device::tv: return "TV";
    case av::Device::input: return "Denon input";
    case av::Device::subA: return "Plug A";
    case av::Device::subB: return "Plug B";
    default: return "Scene";
    }
}

static const char* plugLabel(MockEquipment::PlugTest test) {
    switch (test) {
    case MockEquipment::PlugTest::slow: return "Plug B slow";
    case MockEquipment::PlugTest::offline: return "Plug B lost";
    case MockEquipment::PlugTest::stuck: return "Plug B stuck";
    default: return "Plug B normal";
    }
}

static std::string powerText(av::Power value) {
    if (value == av::Power::on) return "On";
    if (value == av::Power::off) return "Off";
    return "?";
}

void Room::press(Key key, Millis now) {
    if (!power.accept(now, key)) return;
    const auto enabled = controls(now);
    switch (key) {
    case Key::off: select(Scene::off, now); break;
    case Key::disc: select(Scene::disc, now); break;
    case Key::shield: select(Scene::shield, now); break;
    case Key::roku: select(Scene::roku, now); break;
    case Key::phone: select(Scene::phone, now); break;
    case Key::scenes: if (target != Scene::off) menu = !menu; break;
    case Key::mute: if (enabled.volume) muted = !muted; break;
    case Key::play:
        if (enabled.playback) playback.toggle(now);
        break;
    case Key::next: case Key::previous:
        if (!enabled.playback) break;
        track = (track + (key == Key::next ? 1 : 2)) % 3;
        playback = {0, playback.duration, now, playback.playing};
        break;
    default: break;
    }
    update(now);
}

void Room::turn(int steps, Millis now) {
    if (!power.accept(now, Key::none, true) || !controls(now).volume) return;
    halfDb = std::clamp(halfDb + std::clamp(steps, -200, 200), -160, 0);
    menu = false;
}

Dashboard Room::snapshot(Millis now) const {
    Dashboard d{};
    auto& face = d.face;
    face.screen = power.screen;
    face.menu = menu;
    face.canTurnOff = canTurnOff();
    face.controls = controls(now);
    const auto avr = equipment.receiver.at(now);
    const auto tv = equipment.tv.at(now);
    const auto input = equipment.input.at(now);
    const auto route = avr == av::Power::off ? "Standby" :
                       avr == av::Power::on && !input.empty() ? input : "Unknown";
    const bool off = target == Scene::off;
    const bool mapped = player() != Scene::off && !config.forScene(target).equipment.input.empty();
    d.rows = {PanelRow{"Denon", route},
              {"LG webOS", tv == av::Power::on ? "HDMI 2" : tv == av::Power::off ? "Standby" : "Unknown"},
              {"Playback", face.controls.playback ? name(attached) : mapped ? "Waiting" : "None"},
              {"Subs A / B", powerText(equipment.subA.at(now)) + "  /  " + powerText(equipment.subB.at(now))}};
    if (face.controls.volume) {
        face.showDb(halfDb / 2.0, 0);
        face.muted = muted;
    }
    if (face.controls.playback) {
        const auto info = sample(attached);
        face.source = name(attached);
        face.audio = info.audio;
        face.detail = attached == Scene::phone ? songs[track] : info.video;
        face.showPlayback(playback, now);
        d.status = face.playing ? "Playing" : "Paused";
        if (attached == Scene::phone) d.note = std::string("Up next   ") + songs[(track+1)%3];
        else d.note = face.source + "   /   Chapter " + std::to_string(track + 1);
    } else if (off) {
        d.status = "Room off";
        d.note = "Choose a scene on the dial";
    } else {
        face.source = route;
        face.audio = !mapped ? "No player" : avr == av::Power::unknown ? "Denon unavailable" :
                     std::string("Switching to ") + name(player());
        d.status = face.audio;
        d.note = "Choose a scene on the dial";
    }

    d.plugTest = plugLabel(devices.test());
    d.fault = devices.test() != MockEquipment::PlugTest::normal;
    if (worker.status().phase != av::Phase::ready) {
        showTransition(d, now);
    } else if (off && (avr != av::Power::off || tv != av::Power::off ||
                       equipment.subA.at(now) != av::Power::off || equipment.subB.at(now) != av::Power::off)) {
        d.status = "Room state unknown";
        face.notice = "Check room";
        face.warning = true;
    } else if (mapped && !face.controls.playback) {
        face.warning = true;
        face.notice = avr == av::Power::unknown ? "Reading expired" : "Check input";
        d.rows[2].value = "Unknown";
    } else if (config.forScene(target).equipment.sound &&
               (equipment.subA.at(now) == av::Power::unknown || equipment.subB.at(now) == av::Power::unknown)) {
        face.warning = true;
        face.notice = equipment.subA.at(now) == av::Power::unknown ? "Plug A unavailable" : "Plug B unavailable";
        d.note = face.notice;
    } else if (avr == av::Power::on && !config.forScene(target).audio.empty()) {
        const auto& reading = receiver();
        d.audioSummary = reading.zone.listeningMode;
        if (reading.signal && reading.signal->compression)
            d.audioSummary += std::string("     /     Compression ") + denon::name(*reading.signal->compression);
        if (reading.signal && reading.signal->dynamicVolume)
            d.audioSummary += std::string("     /     Dynamic Vol ") + denon::name(*reading.signal->dynamicVolume);
        for (const auto& setting : config.forScene(target).audio) {
            if (!denon::matches(reading, setting.value).has_value()) {
                d.note = setting.label + " unavailable";
                face.notice = d.note;
                face.warning = true;
                break;
            }
        }
    }
    return d;
}

void Room::showTransition(Dashboard& d, Millis now) const {
    auto& face = d.face;
    const bool off = target == Scene::off;
    using av::Phase;
    const auto& step = worker.status();
    d.retry = step.phase == Phase::failed;
    const std::string device = deviceName(step.command);
    if (step.phase == Phase::lead || step.phase == Phase::settling) {
        const bool lead = step.phase == Phase::lead;
        const auto countdown = "in " + std::to_string((step.remaining + 999)/1000) + " s";
        d.status = (lead ? "Denon off " : "Subs on ") + countdown;
        d.note = lead ? "Both plugs confirmed off" : "Waiting for receiver to settle";
        face.notice = lead ? "Denon off" : d.status;
        if (lead) face.detail = countdown;
    } else if (d.retry) {
        d.status = device + " timed out";
        face.notice = off ? device : d.status;
        face.warning = true;
        if (off) face.detail = "Timed out";
        d.note = off && equipment.receiver.at(now) == av::Power::on ?
                 "Shutdown paused. Denon stays on." : "Check the device and retry.";
    } else {
        d.status = (step.command.device == av::Device::audio ? "Setting " : "Waiting for ") + device;
        const auto attempt = "Attempt " + std::to_string(step.attempt) + " of " + std::to_string(config.timing.maxAttempts);
        const bool missing = step.phase == Phase::missing;
        d.note = attempt + (missing ? "   /   No reading" : "   /   Checking state");
        face.warning = missing;
        face.notice = off ? device : missing ? device + " unavailable" : d.status;
        if (off) face.detail = missing ? "No reading" : "Waiting";
        else if (!face.controls.playback) face.detail = attempt;
    }
}
} // namespace sim
