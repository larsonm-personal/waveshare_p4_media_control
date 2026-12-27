#include "config/config_store.h"
#include "home_assistant/home_assistant.h"
#include <switch_links.h>
#ifdef _WIN32
#include "home_assistant/switch_action.h"
#endif
#include <home_assistant/ha_switches.h>
#include <iostream>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace {
using namespace av;
using sim::Json;
#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test))                                                                                         \
            throw std::runtime_error("line " + std::to_string(__LINE__) + ": " #test);                       \
    } while (false)

ha::Reply response(const std::string& id, const std::string& state) {
    return ha::decode(id, 200, Json{{"entity_id", id}, {"state", state}}.dump());
}

// Feed the real sequencer with switch observations and two synthetic power readings.
struct Trial {
    State seen;
    Sequence worker;
    ha::Switches switches;
    Trial(const sim::Config& room, const Json& connection)
        : worker(room.timing),
          switches(ha_enrollment::resolveSwitchLinks(room.switches, connection).entities, room.timing) {
        worker.start(room.targets.front().equipment, 0);
    }
    Decision poll(Millis now) {
        seen.receiver.record(Power::on, now, now);
        seen.tv.record(Power::on, now, now);
        switches.sample(seen);
        return worker.poll(seen, now, {}, switches.inFlight());
    }
    std::optional<std::string> request(Millis now) { return switches.nextRead(poll(now), now); }
    ha::SwitchAction dispatch(size_t slot, Power goal, Millis now) {
        const auto step = poll(now);
        CHECK(step.phase == Phase::send && step.command.device == Device::outlet);
        CHECK(step.command.slot == slot && step.command.power == goal);
        auto action = switches.beginWrite(step, now);
        CHECK(action && action->on == (goal == Power::on));
        CHECK(!switches.beginWrite(step, now));
        CHECK(!request(now));
        return *action;
    }
};

Json bindings(const char* first = "switch.private_z") {
    return {
        {"switches", {{"sub_a", {{"entity_id", first}}}, {"sub_b", {{"entity_id", "switch.private_a"}}}}}};
}

void feedback(const sim::Config& room) {
    Trial unlinked(room, {{"subwoofers", {"switch.private_z", "switch.private_a"}}});
    for (Millis t = 0; t < 12000; t += 125)
        CHECK(!unlinked.request(t));
    CHECK(unlinked.poll(12000).phase == Phase::failed);

    Trial idle(room, bindings());
    Millis now = 0;
    for (const auto* state : {"unknown", "unavailable", "standby"}) {
        const auto id = idle.request(now);
        CHECK(id && *id == "switch.private_z");
        idle.switches.recordRead(response(*id, state), now + 25);
        CHECK(!idle.request(now + 50) && idle.seen.outlet(0).at(now + 50) == Power::unknown);
        now += room.timing.timeout;
    }
    CHECK(idle.poll(12000).phase == Phase::failed);

    // A late answer to a GET started before a write cannot confirm that write.
    Trial test(room, bindings());
    const auto waiting = test.poll(0);
    auto id = test.request(10);
    CHECK(id && !test.request(11));
    test.switches.recordRead(response(*id, "on"), 12);
    CHECK(test.switches.nextRead(waiting, 15) == id); // Refresh still outstanding.
    test.dispatch(0, Power::off, 20);
    test.switches.recordWrite(ha::Outcome::ok);
    test.switches.recordRead(response(*id, "off"), 30);
    CHECK(test.poll(30).phase == Phase::confirming);
    CHECK(test.seen.outlet(0).at(30) == Power::unknown);
    CHECK(test.request(40) == id);
    test.switches.recordRead(response(*id, "off"), 50);
    CHECK(test.switches.inFlight().device == Device::none);
    test.switches.startScene();
    test.worker.start(room.targets.front().equipment, 50);
    CHECK(test.request(55) == id);
    test.switches.recordRead(response(*id, "off"), 4056); // Too late for this attempt, even within maxAge.
    CHECK(test.poll(4056).phase == Phase::missing && test.seen.outlet(0).at(4056) == Power::unknown);

    auto slow = room;
    slow.timing.timeout = 6000;
    Trial stale(slow, bindings());
    const auto pending = stale.request(0);
    CHECK(pending);
    stale.switches.recordRead(response(*pending, "off"), maxAge);
    CHECK(stale.poll(maxAge).phase == Phase::missing);
    CHECK(!stale.request(5999) && stale.request(6000) == pending);
}

void replacement(const sim::Config& room) {
    Trial test(room, bindings());
    const auto id = test.request(0);
    CHECK(id);
    test.switches.recordRead(response(*id, "on"), 50);
    test.dispatch(0, Power::off, 50);
    CHECK(!test.request(75)); // POST has not returned yet.
    test.switches.recordWrite(ha::Outcome::retry);
    CHECK(test.request(100) == id && test.worker.status().phase == Phase::confirming);
    test.switches.recordRead(response(*id, "unknown"), 125);
    CHECK(!test.request(4049) && test.request(4050) == id);
    test.switches.startScene();
    test.worker.start({}, 4100); // Even an empty replacement must account for the write.
    CHECK(test.poll(4100).phase == Phase::finishing);
    test.switches.recordRead(response(*id, "off"), 4125);
    CHECK(test.switches.inFlight().device == Device::outlet && test.request(4150) == id);
    test.switches.recordRead(response(*id, "off"), 4200);
    CHECK(test.switches.inFlight().device == Device::none && test.poll(4200).phase == Phase::ready);
}

void delayedFeedback(const sim::Config& room) {
    // The service accepted Off, but its first state response still says On.
    Trial test(room, bindings());
    const auto id = test.request(0);
    CHECK(id);
    test.switches.recordRead(response(*id, "on"), 25);
    test.dispatch(0, Power::off, 25);
    test.switches.recordWrite(ha::Outcome::ok);
    CHECK(test.request(50) == id);
    test.switches.recordRead(response(*id, "on"), 75);
    const auto retry = 25 + room.timing.timeout;
    CHECK(test.poll(retry - 1).phase == Phase::confirming);
    CHECK(test.request(retry) == id);
    CHECK(!test.request(retry + 1)); // Wait for the same entity, no duplicate GET.
    CHECK(test.worker.status().phase == Phase::missing);
    test.switches.recordRead(response(*id, "off"), retry + 25);
    CHECK(test.request(retry + 25) == "switch.private_a"); // Advance without a second POST.
}

void lostFeedback(const sim::Config& room) {
    Trial test(room, bindings());
    const auto id = test.request(0);
    CHECK(id);
    test.switches.recordRead(response(*id, "on"), 25);
    test.dispatch(0, Power::off, 25);
    test.switches.recordWrite(ha::Outcome::retry);
    // A POST with no answer and a lost connection permit bounded reads only.
    for (unsigned i = 0; i < room.timing.maxAttempts; ++i) {
        const auto now = 50 + i * room.timing.timeout;
        CHECK(test.request(now) == id);
        test.switches.recordRead({ha::Outcome::retry}, now + 25);
        CHECK(!test.request(now + 50));
        CHECK(test.worker.status().phase == Phase::confirming);
    }
    CHECK(test.poll(25 + room.timing.timeout * room.timing.maxAttempts).phase == Phase::failed);
}

void longLead(sim::Config room) {
    // A lead longer than the five-second lifetime must still come to an end.
    room.timing.offLead = 8000;
    Trial test(room, bindings());
    for (Millis now = 0; now < 10000; now += 125) {
        const auto step = test.poll(now);
        if (step.phase == Phase::send) {
            CHECK(step.command.device == Device::receiver && now == 8500);
            return;
        }
        if (const auto id = test.switches.nextRead(step, now))
            test.switches.recordRead(response(*id, "off"), now + 125);
    }
    throw std::runtime_error("Off lead restarted unexpectedly");
}

#ifdef _WIN32
void readSwitch(Trial& test, const sim::Server& server, Millis started, Millis completed) {
    const auto id = test.request(started);
    CHECK(id && !test.request(started + 1));
    test.switches.recordRead(sim::fetch(server, *id), completed);
}

void writeSwitch(Trial& test, const sim::Server& server, size_t slot, Power goal, Millis now,
                 ha::Outcome expected = ha::Outcome::ok) {
    const auto action = test.dispatch(slot, goal, now);
    test.switches.recordWrite(sim::sendSwitch(server, action));
    CHECK(test.switches.lastWrite() == expected);
    test.switches.sample(test.seen);
    CHECK(test.seen.outlet(slot).at(now) == Power::unknown);
}

void serviceReplies(const sim::Config& room, const sim::Server& server) {
    Target lamp;
    lamp.switches.before.push_back({0, true, true, 0, 0});
    Trial on(room, bindings("switch.private_lamp"));
    on.worker.start(lamp, 0);
    readSwitch(on, server, 0, 25);
    writeSwitch(on, server, 0, Power::on, 25);
    readSwitch(on, server, 50, 4025); // Matching feedback at the retry deadline wins.
    CHECK(on.poll(4025).phase == Phase::ready);

    // Reconnect with no cached state. A fresh match needs no second POST.
    Trial again(room, bindings("switch.private_lamp"));
    again.worker.start(lamp, 0);
    readSwitch(again, server, 0, 25);
    CHECK(again.poll(25).phase == Phase::ready);
    const Decision stale{Phase::send, {Device::outlet, Power::on}};
    CHECK(!again.switches.beginWrite(stale, 25)); // Already on.

    Trial stuck(room, bindings("switch.private_stuck"));
    readSwitch(stuck, server, 0, 25);
    for (unsigned attempt = 0; attempt < room.timing.maxAttempts; ++attempt) {
        const auto now = 25 + attempt * (room.timing.timeout + 10);
        if (attempt)
            readSwitch(stuck, server, now - 10, now);
        writeSwitch(stuck, server, 0, Power::off, now);
        readSwitch(stuck, server, now + 25, now + 50);
        CHECK(stuck.poll(now + room.timing.timeout - 1).phase == Phase::confirming);
    }
    CHECK(stuck.poll(25 + room.timing.maxAttempts * (room.timing.timeout + 10)).phase == Phase::failed);

    Trial rejected(room, bindings("switch.private_refused"));
    readSwitch(rejected, server, 0, 25);
    writeSwitch(rejected, server, 0, Power::off, 25, ha::Outcome::stopSession);
    CHECK(rejected.switches.stopped() && !rejected.request(50));
    rejected.switches.startScene();
    rejected.worker.start(lamp, 100);
    CHECK(!rejected.request(100));
    CHECK(sim::sendSwitch(server, {"media_player.example", true}) == ha::Outcome::stopEntity);
    CHECK(sim::sendSwitch(server, {"light.reading", true}) == ha::Outcome::ok);
}

void loopback(const sim::Config& room, const std::string& port) {
    auto config = bindings();
    config["origin"] = "http://127.0.0.1:" + port;
    const auto server = sim::parseServer(config); // No Denon, TV or viewer assignments.
    Trial test(room, config);
    readSwitch(test, server, 0, 25);
    writeSwitch(test, server, 0, Power::off, 25, ha::Outcome::retry); // Applied, then connection lost.
    readSwitch(test, server, 50, 100);
    readSwitch(test, server, 100, 125);
    writeSwitch(test, server, 1, Power::off, 125);
    readSwitch(test, server, 150, 250);
    CHECK(test.poll(250).remaining == 3000);
    CHECK(!test.request(3249));
    readSwitch(test, server, 3250, 3275);
    readSwitch(test, server, 3275, 3300);
    const auto step = test.poll(3300);
    CHECK(step.phase == Phase::send && step.command.device == Device::receiver);
    CHECK(step.command.power == Power::off && test.seen.outlet(1).since() == 250);

    for (const auto* first : {"switch.private_missing", "switch.private_swapped", "switch.private_blocked"}) {
        Trial failed(room, bindings(first));
        for (Millis now = 0; now < 12000; now += 125) {
            if (auto id = failed.request(now))
                failed.switches.recordRead(sim::fetch(server, *id), now + 25);
            CHECK(failed.worker.status().phase == Phase::missing);
        }
        CHECK(failed.poll(12000).phase == Phase::failed);
        CHECK(failed.switches.stopped() == (std::string_view(first) == "switch.private_blocked"));
    }
    serviceReplies(room, server);
}
#endif
} // namespace

int main(int argc, char** argv) try {
    const auto room = sim::parseConfig(sim::factorySettings());
#ifdef _WIN32
    if (argc == 2) {
        loopback(room, argv[1]);
        return 0;
    }
#else
    (void)argv;
#endif
    CHECK(argc == 1);
    // Idle polling skips unlinked roles. A poll in flight at scene selection
    // may finish but must not satisfy that scene's first switch requirement.
    ha::Switches watching({"", "switch.lamp"}, room.timing);
    CHECK(watching.refresh(0) == "switch.lamp");
    CHECK(!watching.refresh(1));
    watching.startScene();
    CHECK(!watching.recordRead(response("switch.lamp", "off"), 5));
    State readings;
    watching.sample(readings);
    CHECK(readings.outlet(1).at(5) == Power::unknown);
    CHECK(watching.refresh(10) == "switch.lamp");
    CHECK(watching.recordRead(response("switch.lamp", "on"), 20));
    CHECK(!watching.refresh(21));
    CHECK(watching.refresh(10 + maxAge / 2) == "switch.lamp");
    watching.recordRead({ha::Outcome::retry}, 30 + maxAge / 2);
    CHECK(!watching.refresh(2 * maxAge));

    watching.startScene();
    CHECK(watching.refresh(10001) == "switch.lamp");
    CHECK(watching.recordRead(response("switch.lamp", "on"), 10002));
    const Decision off{Phase::send, {Device::outlet, Power::off, {}, {}, 1}};
    CHECK(watching.beginWrite(off, 10003).has_value());
    watching.startScene(); // Station lost after dispatch.
    CHECK(!watching.refresh(10004));
    watching.recordWrite(ha::Outcome::retry);
    CHECK(watching.refresh(10005) == "switch.lamp");
    CHECK(watching.recordRead(response("switch.lamp", "off"), 10006));
    CHECK(watching.inFlight().device == Device::none);

    // The lighting service rejected the shared account during a switch GET.
    CHECK(watching.refresh(10005 + maxAge / 2) == "switch.lamp");
    watching.stop();
    CHECK(!watching.recordRead(response("switch.lamp", "on"), 10006 + maxAge / 2));
    watching.sample(readings);
    CHECK(readings.outlet(1).at(10006 + maxAge / 2) == Power::unknown);
    watching.startScene();
    CHECK(!watching.refresh(20000));
    CHECK(!watching.beginWrite(off, 20001));

    feedback(room);
    replacement(room);
    delayedFeedback(room);
    lostFeedback(room);
    longLead(room);
    return 0;
} catch (const std::exception& e) {
    std::cerr << "Switch feedback failed at " << e.what() << '\n';
    return 1;
}
