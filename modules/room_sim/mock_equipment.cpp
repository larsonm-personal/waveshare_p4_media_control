#include "mock_equipment.h"
#include <ui/actions.h>
#include "scenes/scene_run.h"
#include <iterator>
#include <algorithm>
#include <stdexcept>

namespace sim {
namespace {
constexpr const char* songs[] = {"Night Train", "Blue Hour", "Old Town"};
struct Sample {
    const char* audio;
    const char* video;
    int seconds;
};
Sample sample(puck::Scene scene) {
    using puck::Scene;
    switch (scene) {
    case Scene::disc:
        return {"DTS-HD MA", "HEVC  2160p  HDR10", 6730};
    case Scene::shield:
        return {"TrueHD  /  Atmos", "HEVC  2160p  Dolby Vision", 5460};
    case Scene::roku:
        return {"Dolby Digital Plus", "H.264  1080p  SDR", 2580};
    case Scene::phone:
        return {"Stereo", "", 236};
    default:
        return {"", "", 0};
    }
}

} // namespace

using av::Device;
using av::Power;

void MockPlayer::remoteInput(av::Millis available) {
    active = 0;
    joining = true;
    ready = available;
}

void MockPlayer::standby() {
    sessions = {};
    active = 0;
    joining = false;
    ready = 0;
}

PlayerReport MockPlayer::read(puck::Scene source, av::Millis now) {
    if (source == puck::Scene::off || waiting(now))
        return {};
    active = static_cast<std::size_t>(source);
    auto& [clock, track] = sessions[active];
    const auto info = sample(source);
    if (!clock.duration) {
        const av::Millis duration = info.seconds * 1000ULL;
        const auto position = mode == Clock::fixed ? duration * 38 / 100 : joining ? duration * 3 / 8 : 0;
        clock = {position, duration, now, true};
    }
    joining = false;
    if (mode == Clock::fixed)
        clock.sampledAt = now;
    return {source, now, clock, info.audio, info.video, source == puck::Scene::phone ? songs[track] : ""};
}

const char* MockPlayer::nextTitle() const {
    return songs[(sessions[active].track + 1) % 3];
}

void MockPlayer::press(puck::Scene source, puck::Key key, av::Millis now) {
    if (!active || static_cast<std::size_t>(source) != active)
        return;
    auto& clock = sessions[active].clock;
    auto& track = sessions[active].track;
    if (mode == Clock::fixed)
        clock.sampledAt = now;
    if (puck::changesPlayback(key, clock.playingAt(now)))
        clock.toggle(now);
    if (key != puck::Key::next && key != puck::Key::previous)
        return;
    const bool next = key == puck::Key::next;
    track = (track + (next ? 1 : 2)) % 3;
    clock.sampledAt = now;
    if (mode == Clock::fixed) {
        const int percent = int(100 * clock.position / clock.duration);
        clock.position = clock.duration * std::clamp(percent + (next ? 10 : -10), 0, 99) / 100;
    } else
        clock.position = 0;
}

const char* tvLinkName(TvLink link) {
    switch (link) {
    case TvLink::standby:
        return "standby";
    case TvLink::both:
        return "both";
    default:
        return "independent";
    }
}

std::optional<TvLink> tvLinkFromName(std::string_view name) {
    for (auto link : {TvLink::independent, TvLink::standby, TvLink::both})
        if (name == tvLinkName(link))
            return link;
    return {};
}

TvLink parseTvLink(std::string_view value) {
    if (auto link = tvLinkFromName(value); link && *link != TvLink::independent)
        return *link;
    throw std::invalid_argument("Use --tv-link standby or --tv-link both.");
}

const char* tvLinkDescription(TvLink link) {
    switch (link) {
    case TvLink::standby:
        return "TV off puts the Denon in standby.";
    case TvLink::both:
        return "The Denon follows TV power on and off.";
    default:
        return "TV and Denon power are independent.";
    }
}

static std::size_t testOutlet(const SceneSet& room) {
    if (!room.timing.guard.empty())
        return room.timing.guard.back().slot;
    std::size_t slot = 0;
    for (const auto& task : room.targets.front().equipment.switches.before)
        if (task.required && !task.on)
            slot = task.slot;
    return slot;
}

MockEquipment::MockEquipment(const SceneSet& room, TvLink tvLink, MockPlayer::Clock clock,
                             const Snapshot* existing)
    : player(clock), sources(room), link(tvLink), testSlot(testOutlet(room)),
      outlets(room.switches.size(), Power::off), floorDb(room.volume.minDb),
      actual{std::clamp(-32.0, floorDb, room.volume.maxDb), false} {
    avr.signal.emplace();
    if (existing) {
        const auto& saved = *existing;
        link = saved.link;
        tv = saved.tvOn ? Power::on : Power::off;
        tvSource = saved.tvSource;
        avr.zone.power = saved.on ? denon::Power::on : denon::Power::standby;
        avr.zone.listeningMode = saved.sound;
        actual = {saved.db, saved.muted};
        avr.signal->dynamicEq = saved.dynamicEq;
        avr.signal->dynamicVolume = saved.dynamicVolume;
        avr.signal->compression = saved.compression;
        avr.signal->loudness = saved.loudness;
        chooseInput(saved.input);
        for (std::size_t i = 0; i < room.switches.size(); ++i) {
            const auto& id = room.switches[i].id;
            const auto found = saved.outlets.find(id);
            if (found != saved.outlets.end() && found->second)
                outlets[i] = Power::on;
            if (id == saved.testId)
                setPlugTest(saved.test, i);
        }
        return;
    }
    const auto& t = room.targets[room.initial].equipment;
    tv = t.tv == av::Goal::on ? Power::on : Power::off;
    // Only the simulated starting scene describes the initial TV port.
    // Choosing another scene cannot manufacture matching feedback.
    tvSource.input = t.tvInput;
    for (const auto* phase : {&t.switches.before, &t.switches.afterRoute})
        for (const auto& task : *phase)
            outlets.at(task.slot) = task.on ? Power::on : Power::off;
    avr.zone.power = t.receiver == av::Goal::on ? denon::Power::on : denon::Power::standby;
    avr.zone.listeningMode = "Auto";
    avr.signal->dynamicEq = true;
    avr.signal->dynamicVolume = denon::DynamicVolume::off;
    chooseInput(t.input.empty() ? "AUX1" : t.input);
}

MockEquipment::Snapshot MockEquipment::snapshot(const SceneSet& room) const {
    // A lost reply leaves avr.zone.volumeDb behind the physical knob.
    Snapshot result{avr.zone.power == denon::Power::on,
                    tv == Power::on,
                    avr.zone.input,
                    actual.db,
                    actual.muted,
                    avr.zone.listeningMode,
                    avr.signal->compression.value_or(denon::Compression::off),
                    avr.signal->dynamicVolume.value_or(denon::DynamicVolume::off),
                    avr.signal->dynamicEq.value_or(true),
                    avr.signal->loudness.value_or(true),
                    link,
                    {},
                    {},
                    mode,
                    tvSource};
    for (std::size_t i = 0; i < room.switches.size(); ++i) {
        const auto& id = room.switches[i].id;
        result.outlets.emplace(id, outlets[i] == Power::on);
        if (i == testSlot && mode != PlugTest::normal)
            result.testId = id;
    }
    return result;
}

void MockEquipment::reconfigure(const SceneSet& previous, const SceneSet& next) {
    // Restoring the wheel must leave the equipment alone. Switch slots can
    // move between configurations, so carry physical state by stable ID.
    std::vector<Power> states(next.switches.size(), Power::off);
    auto write = pending;
    if (write.device == Device::outlet)
        write = {};
    for (std::size_t i = 0; i < next.switches.size(); ++i) {
        for (std::size_t j = 0; j < previous.switches.size(); ++j) {
            if (next.switches[i].id != previous.switches[j].id)
                continue;
            states[i] = outlets[j];
            if (pending.device == Device::outlet && pending.slot == j) {
                write = pending;
                write.slot = i;
            }
        }
    }
    pending = std::move(write);
    outlets = std::move(states);
    sources = PlayerRoutes(next);
    floorDb = next.volume.minDb;
    mode = PlugTest::normal;
    testSlot = testOutlet(next);
}

void MockEquipment::remoteInput(av::Millis now, const puck::OutputLog& log) {
    if (avr.zone.power != denon::Power::on)
        return;
    const auto input = sources.next(avr.zone.input);
    if (input.empty() || input == avr.zone.input)
        return;
    chooseInput(input);
    player.remoteInput(now + 125); // The player's poll arrives after the receiver's.
    log.line(now, "Remote changed Denon input to " + publicRoute(input));
}

PlayerReport MockEquipment::readPlayer(puck::Scene source, av::Millis now) {
    return player.read(source, now);
}

void MockEquipment::chooseInput(const std::string& input) {
    avr.zone.input = input;
    // The mock AVR reports its own signal when the input locks. Player app
    // metadata can arrive later and must not determine compression support.
    avr.signal->codec = sample(sources.lookup(input)).audio;
    // A delayed audio write belongs to the previous source.
    if (pending.device == Device::audio)
        pending = {};
    // Simulate a signal without codec-specific controls on Bluetooth.
    if (denon::inputFromName(input) == denon::Input::bluetooth) {
        avr.signal->compression.reset();
        avr.signal->loudness.reset();
    } else if (!avr.signal->compression) {
        avr.signal->compression = denon::Compression::off;
        avr.signal->loudness = true;
    }
}

void MockEquipment::applyAudio() {
    if (auto sound = std::get_if<denon::SoundMode>(&audio))
        avr.zone.listeningMode = denon::name(*sound);
    if (auto c = std::get_if<denon::Compression>(&audio))
        avr.signal->compression = *c;
    if (auto v = std::get_if<denon::DynamicVolume>(&audio))
        avr.signal->dynamicVolume = *v;
    if (auto eq = std::get_if<denon::SetDynamicEq>(&audio))
        avr.signal->dynamicEq = eq->enabled;
    if (auto l = std::get_if<denon::SetLoudness>(&audio))
        avr.signal->loudness = l->enabled;
}

void MockEquipment::setPlugTest(PlugTest scenario, std::size_t slot) {
    if (slot >= outlets.size())
        return;
    mode = scenario;
    testSlot = slot;
    if (mode == PlugTest::stuck)
        outlets.at(slot) = Power::on;
}

using Test = MockEquipment::PlugTest;
constexpr struct {
    Test test;
    const char* name{};
} modes[] = {{Test::normal, "normal"},
             {Test::slow, "slow"},
             {Test::offline, "lost"},
             {Test::stale, "stale"},
             {Test::stuck, "stuck"}};

const char* testName(Test test) {
    const auto* found = std::find_if(std::begin(modes), std::end(modes),
                                     [test](const auto& mode) { return mode.test == test; });
    return found == std::end(modes) ? "unknown" : found->name;
}

std::string MockEquipment::testLabel(const SceneSet& room) const {
    const auto& switches = room.switches;
    if (switches.empty())
        return {};
    return switches[testSlot].label + " " + testName(mode);
}

std::optional<Test> parseTest(std::string_view name) {
    const auto* found = std::find_if(std::begin(modes), std::end(modes),
                                     [name](const auto& mode) { return mode.name == name; });
    if (found != std::end(modes))
        return found->test;
    return std::nullopt;
}

void MockEquipment::submit(const av::Decision& step, const denon::Command* setting, av::Millis now,
                           const std::function<void(const char*)>& sent) {
    // A retry must not postpone an already scheduled response.
    if (pending.device != Device::none)
        return;
    const auto& command = step.command;
    if (setting)
        audio = *setting;
    pending = command;
    due = now + 125;
    // Moving the picker must not change a request already in flight.
    const bool selected = command.device == Device::outlet && command.slot == testSlot;
    ignoreWrite = selected && mode == PlugTest::stuck;
    if (selected && mode == PlugTest::slow)
        due = now + 2000;
    if (command.device == Device::input && denon::inputFromName(command.input) == denon::Input::cableSat)
        due = now + 750;
    sent(command.device == Device::outlet ? "Home Assistant model"
         : command.device == Device::tv   ? "LG webOS model"
                                          : "Denon model");
}

void MockEquipment::setLevel(const denon::Command& command, av::Millis now, const puck::OutputLog& log) {
    // A lost reply still changes the receiver. A later poll can discover it.
    if (const auto* change = std::get_if<denon::SetVolume>(&command)) {
        log.volume(now, actual.db, change->db);
        actual.db = change->db;
    } else {
        actual.muted = std::get<denon::SetMute>(command).muted;
        log.mute(now, actual.muted);
    }
    levelDue = now + (dropNext ? PK_ENCODER_TIME_TIMEOUT : 125);
    dropNext = false;
}

void MockEquipment::dropLevelReply(av::Millis now, const puck::OutputLog& log) {
    dropNext = true;
    log.line(now, "The next volume or mute reply will be lost.");
}

void MockEquipment::remoteQuieter(av::Millis now, const puck::OutputLog& log) {
    if (avr.zone.power != denon::Power::on)
        return;
    actual.db = std::max(floorDb, actual.db - 2);
    levelDue = now;
    log.line(now, "Remote changed Denon volume to " + puck::dbText(actual.db) + " dB");
}

void MockEquipment::read(av::State& seen, av::Millis now) {
    linkedChange = false;
    if (now >= due) {
        switch (pending.device) {
        case Device::receiver:
            avr.zone.power = pending.power == Power::on ? denon::Power::on : denon::Power::standby;
            break;
        case Device::tv:
            tv = pending.power;
            if (link == TvLink::both || (link == TvLink::standby && tv == Power::off)) {
                const auto result = tv == Power::on ? denon::Power::on : denon::Power::standby;
                linkedChange = avr.zone.power != result;
                avr.zone.power = result;
            }
            break;
        case Device::input:
            chooseInput(pending.input);
            break;
        case Device::audio:
            applyAudio();
            break;
        case Device::outlet:
            if (!ignoreWrite)
                outlets.at(pending.slot) = pending.power;
            break;
        default:
            break;
        }
        pending = {};
    }
    const bool on = avr.zone.power == denon::Power::on;
    if (!on)
        player.standby();
    if (on && levelAvailable(now)) {
        avr.zone.volumeDb = actual.db;
        avr.zone.muted = actual.muted;
    }
    seen.receiver.record(!reports ? Power::unknown : on ? Power::on : Power::off, now, now);
    seen.tv.record(tv, now, now);
    seen.tvSource.record(tv == Power::on ? tvSource : av::TvSource{}, now, now);
    seen.input.record(reports && on ? avr.zone.input : "", now, now);
    seen.codec.record(reports && on && avr.signal ? avr.signal->codec : "", now, now);
    seen.switches.resize(outlets.size());
    for (std::size_t slot = 0; slot < outlets.size(); ++slot) {
        // Freeze the last sample, including its timestamp. Normal expiry
        // and the post-lead recheck decide when it is no longer usable.
        if (service && slot == testSlot && mode == PlugTest::stale)
            continue;
        const bool lost = !service || (slot == testSlot && mode == PlugTest::offline);
        seen.switches[slot].record(lost ? Power::unknown : outlets[slot], now, now);
    }
}
void runSwitchTrial(const SceneSet& room, MockEquipment copy, std::size_t slot, MockEquipment::PlugTest mode,
                    av::Millis& now, const puck::OutputLog& log) {
    // Prefer All off, then the first scene that actually switches this role off.
    const auto turnsOff = [slot](const auto& task) { return task.slot == slot && !task.on; };
    const auto goal = std::find_if(room.targets.begin(), room.targets.end(), [&](const auto& target) {
        const auto& phases = target.equipment.switches;
        return std::any_of(phases.before.begin(), phases.before.end(), turnsOff) ||
               std::any_of(phases.afterRoute.begin(), phases.afterRoute.end(), turnsOff);
    });
    const auto& label = room.switches.at(slot).label;
    if (goal == room.targets.end()) {
        log.line(now, "Retry test unavailable. No scene turns off " + label + ".");
        return;
    }

    SceneRun trial(room, log, copy.tvLink() != TvLink::independent);
    // Give even a stale test a real, timestamped starting sample.
    copy.setPlugTest(Test::normal, slot);
    copy.setSwitch(slot, Power::on);
    trial.tick(copy, now);
    copy.setPlugTest(mode, slot);
    log.line(now, "Retry test started. " + label + " " + testName(mode) + ".");
    trial.select(*goal, now);
    while (trial.pending()) {
        now += 125;
        trial.tick(copy, now);
    }
    log.line(now, "Retry test ended. Original scene unchanged.");
}
} // namespace sim
