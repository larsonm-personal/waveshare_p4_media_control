// A consumer supplies observations and records accepted requests. No display or room model.
#include <scenes/scene_run.h>
#include <scenes/scene_preview.h>
#include <algorithm>
#include <iostream>
#include <stdexcept>
#ifdef ROOM_TEST_ADAPTER
#include ROOM_TEST_ADAPTER
#else
using Runner = sim::SceneRun;
#endif

namespace {
using av::Millis;
using denon::Compression;

void check(bool ok, const char* reason) {
    if (!ok)
        throw std::runtime_error(reason);
}

struct Receiver {
    denon::Reading avr;
    av::Command outstanding;
    std::vector<std::string> requests;

    Receiver() {
        avr.zone = {denon::Power::on, "Media Player", -45, false, "Auto"};
        auto& signal = avr.signal.emplace();
        signal.codec = "Dolby Digital";
        signal.loudness = true;
        signal.compression = Compression::off;
    }

    const denon::Reading& receiver() const { return avr; }
    const av::Command& inFlight() const { return outstanding; }
    static bool receiverPending() { return false; }
    static bool tvChangedReceiver() { return false; }
    static sim::PlayerReport readPlayer(puck::Scene, Millis) { return {}; }

    void read(av::State& seen, Millis now) const {
        seen.receiver.record(av::Power::on, now, now);
        seen.tv.record(av::Power::on, now, now);
        seen.input.record(avr.zone.input, now, now);
        seen.switches.resize(1);
        seen.switches.front().record(av::Power::on, now, now);
    }

    void submit(const av::Decision& step, const denon::Command* setting, Millis,
                const std::function<void(const char*)>& sent) {
        check(outstanding.device == av::Device::none, "Overlapping writes");
        outstanding = step.command;
        if (outstanding.device == av::Device::input)
            requests.push_back("Denon input " + outstanding.input);
        else if (outstanding.device == av::Device::audio && setting)
            requests.push_back(std::string("Denon compression ") +
                               denon::name(std::get<Compression>(*setting)));
        else if (outstanding.device == av::Device::outlet)
            requests.push_back("Switch " + std::to_string(outstanding.slot));
        else
            throw std::runtime_error("A route change must leave power alone");
        sent("test transport");
    }
};

sim::SceneTarget route(const std::string& name, const std::string& input) {
    sim::SceneTarget target;
    target.label = target.id = name;
    target.equipment.input = input;
    target.equipment.receiver = target.equipment.tv = av::Goal::on;
    target.equipment.switches.afterRoute.push_back({0, true, true, 0, 0});
    return target;
}

void replaceScene() {
    sim::SceneSet room;
    room.switches.push_back({"sub", "Subwoofer"});
    const auto shield = route("Shield", "Media Player");
    auto roku = route("Roku", "CBL/SAT");
    roku.playback = puck::Scene::roku;
    auto disc = route("Disc", "Blu-ray");
    disc.playback = puck::Scene::disc;
    room.targets = {shield, roku, disc};
    Receiver device;
    Runner run(room, {});
    run.select(shield, 0);
    run.tick(device, 0);
    check(!run.pending() && device.requests.empty(), "The initial scene was already satisfied");

    // The old input write will land even though the new target matches the last reading.
    run.select(roku, 1);
    run.tick(device, 1);
    run.select(shield, 2);
    run.tick(device, 2);
    check(run.status().phase == av::Phase::finishing, "Lost the accepted Roku request");
    device.avr.zone.input = "CBL/SAT";
    device.outstanding = {};
    run.tick(device, 751);
    device.avr.zone.input = "Media Player";
    device.outstanding = {};
    run.tick(device, 876);
    check(run.status().phase == av::Phase::ready && !run.pending(), "Shield never confirmed");
    check(device.requests == std::vector<std::string>{"Denon input CBL/SAT", "Denon input Media Player"},
          "Unexpected route requests");
    for (const auto& request : device.requests)
        std::cout << request << '\n';

    // A handheld change alone cannot grant an unconfigured IR route.
    device.avr.zone.input = "CBL/SAT";
    run.tick(device, 900);
    check(run.attachedPlayer() == puck::Scene::roku && !run.navigation(900), "Assumed a Roku IR link");
    run.rokuIrReady = true;
    check(run.navigation(900).player == puck::Scene::roku, "Missing configured IR route");
    device.avr.zone.input = "Blu-ray";
    run.tick(device, 901);
    check(run.attachedPlayer() == puck::Scene::disc && !run.navigation(901), "Disc inherited Roku keys");
}

// Reports can arrive late even after the HTTP request has finished.
struct DelayedReceiver : Receiver {
    Millis started = 0;
    std::string route = "Media Player";
    av::Power outlet = av::Power::on;
    std::optional<Millis> codecStamp;
    // cppcheck-suppress duplInheritedMember
    void read(av::State& seen, Millis now) const {
        seen.receiver.record(av::Power::on, started, now);
        seen.tv.record(av::Power::on, started, now);
        seen.input.record(route, started, now);
        if (codecStamp && avr.signal)
            seen.codec.record(avr.signal->codec, *codecStamp, now);
        seen.switches.resize(2);
        seen.switches[0].record(av::Power::off, now, now);
        seen.switches[1].record(outlet, started, now);
    }
};

void outletFeedback() {
    sim::SceneSet room;
    room.switches = {{"a", "Left"}, {"b", "Right"}};
    sim::SceneTarget quiet;
    quiet.id = "quiet";
    quiet.equipment.switches.before = {{1, false, true, 0, 0}};
    DelayedReceiver device;
    Runner run(room, {});
    run.select(quiet, 10);
    run.tick(device, 10);
    device.outstanding = {};
    run.tick(device, 20);
    check(run.pending(), "Acknowledgement or matching state on outlet A satisfied B");
    device.started = 9;
    device.outlet = av::Power::off;
    run.tick(device, 30);
    check(run.pending(), "A pre-write reading confirmed outlet B");
    device.started = 40;
    run.tick(device, 40);
    check(run.status().phase == av::Phase::ready && device.requests == std::vector<std::string>{"Switch 1"},
          "Expected one write and a fresh read of B");
}

void feedback() {
    sim::SceneSet room;
    room.timing.maxAttempts = 2;
    room.timing.timeout = 250;
    auto night = route("Night", "Media Player");
    night.equipment.switches = {};
    night.audio.push_back({"Compression", Compression::high});
    auto cinema = night;
    cinema.id = "cinema";
    cinema.audio.front().value = Compression::off;
    DelayedReceiver device;
    Runner run(room, {});
    run.tick(device, 0);
    const auto off = sim::previewScene(room, cinema, run.seen(), device.avr, 0);
    const auto high = sim::previewScene(room, night, run.seen(), device.avr, 0);
    check(off.back().matches == true && high.back().matches == false, "Combined two presets on one player");
    check(!sim::previewScene(room, night, run.seen(), device.avr, av::maxAge).back().matches,
          "Expired snapshot satisfied a goal");
    run.select(cinema, 10);
    run.tick(device, 10);
    check(device.requests.empty() && !run.pending(), "Wrote matching settings");
    run.select(night, 20);
    run.tick(device, 20);
    check(device.requests.size() == 1, "Missing audio write");

    // An acknowledgement and a late, matching sample cannot confirm a write.
    device.outstanding = {};
    device.avr.signal->compression = Compression::high;
    device.started = 18;
    run.tick(device, 30);
    check(run.pending(), "Accepted a pre-write sample");
    device.started = 40;
    device.avr.signal.reset();
    run.tick(device, 40);
    check(run.pending(), "Missing feedback was mistaken for confirmation");
    device.avr.signal = Receiver{}.avr.signal;
    device.avr.signal->compression = Compression::high;
    device.avr.zone.input = "Blu-ray";
    device.started = 50;
    run.tick(device, 50);
    check(run.pending(), "Used compression from the wrong input");
    device.avr.zone.input = "Media Player";
    device.started = 60;
    run.tick(device, 60);
    check(!run.pending() && run.status().phase == av::Phase::ready && device.requests.size() == 1,
          "A fresh observation did not settle the original request");

    // A lost input reply still gets a fresh read before any retry.
    auto disc = cinema;
    disc.equipment.input = "Blu-ray";
    disc.audio.clear();
    run.select(disc, 100);
    run.tick(device, 100);
    device.outstanding = {};
    device.started = 90;
    device.route = "Blu-ray";
    run.tick(device, 350);
    check(run.pending() && device.requests.size() == 2, "Accepted an old input or sent a blind retry");
    device.started = 370;
    run.tick(device, 370);
    check(!run.pending() && device.requests.size() == 2 && run.status().phase == av::Phase::ready,
          "Replayed a successful input change after a lost reply");
}

sim::SceneTarget conditional() {
    auto scene = route("Movie", "Media Player");
    scene.equipment.switches = {};
    scene.codecRule =
        sim::CodecRule{"Dolby Digital", Compression::high, Compression::low, sim::UnknownCodec::skip};
    return scene;
}

void codecTiming() {
    sim::SceneSet room;
    room.timing.maxAttempts = 2;
    room.timing.timeout = 250;
    Runner run(room, {});
    auto goal = conditional();
    DelayedReceiver device;
    const auto sample = [&](Millis at) {
        device.started = at;
        run.tick(device, at);
    };

    // The new input may be confirmed while diagnostics still describe the prior input.
    device.route = device.avr.zone.input = "Blu-ray";
    device.codecStamp = 0;
    sample(0);
    run.select(goal, 100);
    sample(100);
    check(device.requests == std::vector<std::string>{"Denon input Media Player"} && run.ruleResult().empty(),
          "Chose a codec on the starting route");
    device.outstanding = {};
    device.route = device.avr.zone.input = "Media Player";
    device.codecStamp = 110; // Started before the new route was confirmed.
    sample(150);
    check(run.pending() && run.ruleResult().empty(), "Old input diagnostics chose a branch");
    device.avr.signal->codec = "DTS-HD MA";
    device.codecStamp = 400;
    sample(400); // A valid sample on the deadline wins.
    check(device.requests.back() == "Denon compression Low" &&
              run.ruleResult().find("else") != std::string::npos,
          "Missed the new codec");
    device.outstanding = {};
    device.avr.signal->compression = Compression::low;
    sample(450);
    check(!run.pending(), "False branch never finished");

    // No new diagnostics for this selection. A cached match is still too old.
    run.select(goal, 500);
    sample(500);
    sample(749);
    check(run.pending() && run.ruleResult().empty(), "Skipped before timeout");
    sample(750);
    check(run.status().phase == av::Phase::ready && run.ruleResult().find("skip") != std::string::npos,
          "Stale codec ran a branch");
    goal.codecRule->unknown = sim::UnknownCodec::fail;
    device.avr.signal.reset();
    run.select(goal, 800);
    sample(800);
    sample(1050);
    check(run.status().phase == av::Phase::failed && run.ruleResult().find("fail") != std::string::npos &&
              device.requests.size() == 2,
          "Missing signal fell through to else");
}

void codecRetries() {
    sim::SceneSet room;
    room.timing.maxAttempts = 2;
    room.timing.timeout = 250;
    std::vector<std::string> log;
    Runner run(room, puck::OutputLog([&](const auto& line) { log.push_back(line); }));
    auto goal = conditional();
    DelayedReceiver device;
    const auto tick = [&](Millis at) {
        device.outstanding = {};
        device.started = at;
        device.codecStamp = at;
        run.tick(device, at);
    };
    run.select(goal, 0);
    tick(0);
    device.avr.signal->codec = "DTS-HD MA"; // Changing soundtrack cannot change this choice.
    tick(250);
    tick(500);
    check(run.status().phase == av::Phase::failed &&
              device.requests == std::vector<std::string>{"Denon compression High", "Denon compression High"},
          "Changed branch or exceeded write budget");
    check(std::count_if(log.begin(), log.end(),
                        [](const auto& line) { return line.find("then ->") != std::string::npos; }) == 1,
          "Announced the same decision more than once");

    run.select(goal, 600);
    tick(600);
    check(device.requests.back() == "Denon compression Low", "A new selection reused the prior choice");
    auto replacement = goal;
    replacement.id = "music";
    replacement.codecRule.reset();
    run.select(replacement, 610);
    tick(610);
    tick(900);
    check(device.requests.size() == 3 && run.ruleResult().empty() && !run.pending(),
          "Replayed cancelled goal");

    // The conditional cannot run ahead of required switch confirmation.
    room.switches = {{"a", "Left"}, {"b", "Right"}};
    Runner guarded(room, {});
    goal.equipment.switches.afterRoute = {{1, false, true, 0, 0}};
    guarded.select(goal, 1000);
    for (const auto now : {1000u, 1250u, 1500u}) {
        device.outstanding = {};
        device.codecStamp = device.started = now;
        guarded.tick(device, now);
    }
    check(guarded.status().phase == av::Phase::failed && guarded.ruleResult().empty() &&
              device.requests.size() == 5 && device.requests.back() == "Switch 1",
          "Rule bypassed an outlet guard");
}

void compression() {
    sim::SceneSet room;
    room.timing.timeout = 2000;
    room.timing.maxAttempts = 2;
    Runner run(room, {});
    Receiver device;
    auto& control = run.goals.receiver;
    const auto& reading = device.receiver();

    // The live transport lost its reply. A fresh reading confirms success before a retry.
    control.request(Compression::medium, reading, 0, run.output);
    const auto level = control.poll(&reading, 0, run.output, true).change;
    check(level == Compression::medium, "Expected Medium");
    control.sent(0, run.output, "Denon HTTP", true);
    std::cout << "Denon compression " << denon::name(*level) << '\n';
    device.avr.signal->compression = *level;
    const auto step = control.poll(&reading, 2000, run.output, true);
    check(step.satisfied && !step.change && !control.pending(), "Replayed a confirmed receiver change");

    // An unchanged readback uses the same bounded goal through SceneRun.
    control.request(Compression::off, reading, 2100, run.output);
    run.tick(device, 2100);
    device.outstanding = {};
    check(!control.request(Compression::off, reading, 2200, run.output), "Double press restarted the goal");
    run.tick(device, 4099);
    check(device.requests.size() == 1, "Retried too early");
    run.tick(device, 4100);
    device.outstanding = {};
    run.tick(device, 6100);
    check(!control.pending() &&
              device.requests == std::vector<std::string>{"Denon compression Off", "Denon compression Off"},
          "Wrong retry budget");
}
} // namespace

int main() try {
    replaceScene();
    feedback();
    outletFeedback();
    codecTiming();
    codecRetries();
    compression();
} catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
}
