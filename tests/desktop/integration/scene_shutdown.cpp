#include "config/config_store.h"
#include "home_assistant/switch_action.h"
#include <switch_links.h>
#include <denon/windows.h>
#include <scenes/scene_run.h>
#include <iostream>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace {
// Blocking loopback clients on a virtual clock. Only the TV is a fixed reading.
struct Equipment {
    denon::WindowsReceiver client;
    sim::Server server{};
    ha::Switches switches;
    denon::Reading avr{};
    av::Command standby;

    const denon::Reading& receiver() const { return avr; }
    static sim::PlayerReport readPlayer(puck::Scene, av::Millis) { return {}; }
    static bool tvChangedReceiver() { return false; }
    bool receiverPending() const { return standby.device == av::Device::receiver; }
    const av::Command& inFlight() const { return receiverPending() ? standby : switches.inFlight(); }

    void read(av::State& seen, av::Millis now) {
        avr.zone = client.readZone();
        standby = {};
        const bool on = avr.zone.power == denon::Power::on;
        seen.receiver.record(on ? av::Power::on : av::Power::off, now, now);
        seen.tv.record(av::Power::off, now, now);
        switches.sample(seen);
    }

    void submit(const av::Decision& step, const denon::Command*, av::Millis now,
                const std::function<void(const char*)>& sent) {
        if (auto action = switches.beginWrite(step, now)) {
            switches.recordWrite(sim::sendSwitch(server, *action, [&] { sent("Home Assistant HTTP"); }));
        } else if (step.command.device == av::Device::receiver && step.command.power == av::Power::off) {
            client.send(denon::Power::standby, nullptr, [&] {
                standby = step.command;
                sent("Denon HTTP");
            });
        } else {
            throw std::runtime_error("Unexpected shutdown command");
        }
    }

    void observeSwitch(const av::Decision& step, av::Millis now) {
        if (auto id = switches.nextRead(step, now))
            switches.recordRead(sim::fetch(server, *id), now);
    }
};
} // namespace

int main(int argc, char** argv) try {
    if (argc != 3)
        return 1;
    const auto room = sim::parseConfig(sim::factorySettings());
    const sim::Json links = {
        {"origin", std::string("http://127.0.0.1:") + argv[2]},
        {"switches",
         {{"sub_a", {{"entity_id", "switch.private_z"}}}, {"sub_b", {{"entity_id", "switch.private_a"}}}}}};
    Equipment devices{
        denon::WindowsReceiver("127.0.0.1", "AVR-X3900H", static_cast<unsigned short>(std::stoi(argv[1]))),
        sim::parseServer(links),
        ha::Switches(ha_enrollment::resolveSwitchLinks(room.switches, links).entities, room.timing)};
    sim::SceneRun run(room, puck::OutputLog::serial("LOOPBACK"));
    devices.switches.startScene();
    run.select(room.targets.front(), 0);
    for (av::Millis now = 0; run.pending() && now < 60000; now += 125) {
        run.tick(devices, now);
        devices.observeSwitch(run.status(), now);
    }
    if (run.pending())
        throw std::runtime_error("Shutdown did not finish");
    return run.status().phase == av::Phase::ready ? 0 : 2;
} catch (const std::exception& e) {
    std::cerr << e.what() << '\n';
    return 1;
}
