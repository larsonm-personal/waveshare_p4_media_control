#include "denon/denon_demo.h"
#include "denon/denon_trial.h"
#include "simulator/room.h"
#include "config/config_store.h"
#include <algorithm>
#include <iostream>

using namespace sim;
#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test)) {                                                                                       \
            std::cerr << "Output log: " #test "\n";                                                          \
            return 1;                                                                                        \
        }                                                                                                    \
    } while (false)

int main(int argc, char** argv) {
    std::vector<std::string> lines;
    puck::OutputLog log([&](const std::string& line) { lines.push_back(line); });
    auto count = [&](const std::string& text) {
        return std::count_if(lines.begin(), lines.end(),
                             [&](const auto& line) { return line.find(text) != std::string::npos; });
    };

    auto config = parseConfig(factorySettings());
    config.timing.timeout = 500;
    config.timing.maxAttempts = 3;
    Room room(config, {}, TvLink::independent, {}, log);
    lines.clear();
    room.turn(1, 5);
    room.press(Key::play, 10);
    room.press(Key::settings, 15);
    room.turn(2, 20);
    room.update(79);
    CHECK(lines.size() == 1 && count("Sent Play/Pause to Shield") == 1);
    room.update(80);
    CHECK(lines.size() == 2);
    CHECK(lines.back() == "[80 ms] SIM  Sent Denon volume +0.5 dB to -31.5 dB via room model");

    // A stuck output uses the configured budget, then goes quiet until a manual retry.
    room.setPlugTest(MockEquipment::PlugTest::stuck);
    room.press(Key::off, 125);
    for (Millis now = 250; now <= 2500; now += 125)
        room.update(now);
    CHECK(count("Sent Plug B off") == 3);
    CHECK(count("500 ms timeout, 2 retries") == 2); // Plug A and the first Plug B request.
    CHECK(count("[750 ms] SIM  Write retry 1/2  Sent Plug B off") == 1);
    CHECK(count("[1250 ms] SIM  Write retry 2/2  Sent Plug B off") == 1);
    CHECK(count("Stopped. Plug B timed out on attempt 3/3") == 1);
    CHECK(count("Sent Denon off") == 0);
    room.setPlugTest(MockEquipment::PlugTest::normal);
    room.retry(2625);
    for (Millis now = 2750; now <= 6750; now += 125)
        room.update(now);
    CHECK(count("Manual retry of Off") == 1 && count("Sent Plug B off") == 4);
    CHECK(count("Sent Denon off") == 1 && count("Off ready") == 1);

    // Missing observations can use a retry budget without a single write.
    config.timing.maxAttempts = 2;
    Room lost(config, {}, TvLink::independent, {}, log);
    lines.clear();
    lost.setPlugTest(MockEquipment::PlugTest::offline);
    lost.press(Key::off, 125);
    for (Millis now = 250; now <= 2000; now += 125)
        lost.update(now);
    CHECK(count("Waiting for Plug B reading") == 2);
    CHECK(count("Read retry 1/1  Waiting for Plug B reading") == 1);
    CHECK(count("Sent Plug B") == 0 && count("Stopped.") == 1);

    // A sample frozen during the lead looks off, but cannot pass the recheck.
    Room frozen(config, {}, TvLink::standby, {}, log);
    lines.clear();
    frozen.select("phone", 125);
    for (Millis now = 125; now <= 375; now += 125)
        frozen.update(now);
    CHECK(frozen.decision().phase == av::Phase::lead);
    frozen.applyTest(MockEquipment::PlugTest::stale, 500);
    frozen.update(3375);
    CHECK(frozen.seen().outlet(1).at(3375) == av::Power::off);
    CHECK(frozen.snapshot(3375).note == "Audio off  /  1/2  /  Stale reading");
    for (Millis now = 3500; now <= 5000; now += 125)
        frozen.update(now);
    CHECK(count("(stale, no write)") == 2 && count("Read retry 1/1") == 1);
    CHECK(count("Linked TV standby blocked") == 1 && count("Sent TV off") == 0);
    CHECK(count("Sent Plug B off") == 1 && count("Sent Denon off") == 0);

    // Run the firmware diagnostic against every role in the three-switch example.
    CHECK(argc == 2);
    auto example = parseConfig(readSettings(argv[1]));
    example.initial = example.sceneIndex("shield");
    for (auto& role : example.switches)
        role.id = "private-" + role.id;
    const MockEquipment original(example);
    using Test = MockEquipment::PlugTest;
    struct Trial {
        Test mode;
        int sends, waits, writeRetries, readRetries;
    };
    constexpr Trial trials[] = {{Test::normal, 1, 0, 0, 0},
                                {Test::slow, 1, 0, 0, 0},
                                {Test::offline, 0, 3, 0, 2},
                                {Test::stale, 1, 2, 0, 2}, // The frozen sample cannot authorize either retry.
                                {Test::stuck, 3, 0, 2, 0}};
    for (size_t slot = 0; slot < example.switches.size(); ++slot) {
        const auto& role = example.switches[slot];
        const bool lamp = role.id == "private-lamp";
        for (const auto& t : trials) {
            lines.clear();
            Millis now = 0;
            runSwitchTrial(example, original, slot, t.mode, now, log);
            CHECK(count("Retry test ended") == 1 && count("Retry test started. " + role.label) == 1);
            CHECK(count(lamp ? "[Lamp off]" : "[Audio off]") > 0);
            CHECK(count("switch.") == 0 && count(role.id) == 0);
            const bool failed = t.writeRetries + t.readRetries == 2;
            CHECK(count("Skipped optional switch") == (failed && lamp));
            CHECK(count("Stopped.") == (failed && !lamp));
            CHECK(count("Denon standby blocked") == (failed && !lamp));
            CHECK(count("Sent Denon off") == (!lamp && !failed));
            CHECK(count("Sent TV off") == (!lamp && !failed));
            CHECK(count(" ready") + count("Stopped.") == 1);
            CHECK(count("retry 1/2") == int(failed) && count("retry 2/2") == int(failed));
            CHECK(count("Sent " + role.label + " off") == t.sends);
            CHECK(count("Waiting for " + role.label + " reading") == t.waits);
            CHECK(count("(stale, no write)") == (t.mode == Test::stale ? t.waits : 0));
            CHECK(count("Read retry") == t.readRetries && count("Write retry") == t.writeRetries);
        }
    }
    CHECK(original.test() == Test::normal && original.receiver().zone.power == denon::Power::on);

    // Controller reads are distinct from retries of a volume command.
    DenonTrial trial(-45, log);
    denon::Zone zone{denon::Power::on, "private-input", -45, false, "Stereo"};
    trial.record(zone, 0, 1);
    trial.arm(2);
    trial.turn(-1, 3);
    CHECK(trial.dispatch(4));
    trial.sent(5);
    trial.record(zone, 6, 7);
    zone.volumeDb = -45.5;
    trial.record(zone, 257, 258);
    CHECK(count("Sent Denon volume") == 1 && count("readback retry 1/2") == 1);
    CHECK(count("confirmed -45.5 dB (255 ms from gesture)") == 1 && count("private-input") == 0);
    CHECK(count("from -45.0 to -45.5 dB") == 1);
    zone.volumeDb = -47;
    trial.record(zone, 1300, 1310);
    CHECK(count("Denon now reports -47.0 dB. Controls locked.") == 1);
    CHECK(trial.elapsed() == "255 ms" && !trial.snapshot(1310).canArm);

    DenonDemo demo(log);
    lines.clear();
    demo.turn(1, 10);
    demo.turn(1, 20);
    CHECK(lines.empty());
    demo.update(250);
    demo.update(600);
    CHECK(count("Sent Denon volume +1.0 dB") == 1);
    CHECK(count("Denon confirmed") == 1);
}
