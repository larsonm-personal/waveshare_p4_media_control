#include <denon/avr.h>
#include <ha_observer.h>
#include <sequence.h>
#include <volume.h>
#include <iostream>
#include <string_view>

// One encoder detent, an absolute request and a fresh receiver observation.
static bool volumeStep() {
    volume::Dial dial({-80.0, -25.0, 0.5});
    dial.observe({-40.0, false}, 1, 2);
    if (!dial.turn(-1, 4))
        return false;
    const auto change = dial.next(5, volume::Batch::complete);
    if (!change || !std::holds_alternative<volume::SetVolume>(*change))
        return false;
    const double db = std::get<volume::SetVolume>(*change).db;
    const auto path = denon::commandPath(denon::SetVolume{db});
    if (!path || db != -40.5)
        return false;
    std::cout << db << " dB -> " << *path << '\n';

    const auto zone = denon::parseZone(
        "<rx><cmd><zone1>ON</zone1></cmd><cmd><zone1><source>BD</source></zone1></cmd>"
        "<cmd><zone1><volume>-40.5</volume></zone1></cmd><cmd><zone1>off</zone1></cmd><cmd/></rx>");
    if (!zone || zone->power != denon::Power::on || zone->input != "BD" || zone->volumeDb != db ||
        !zone->muted.has_value())
        return false;
    dial.observe({*zone->volumeDb, *zone->muted}, 6, 7);
    return !dial.waiting();
}

// The remote maps its own HA entity to a slot. The sequencer only sees that slot.
static bool switchDecision() {
    av::State seen;
    seen.switches.resize(1);
    av::Target scene;
    scene.switches.before.push_back({0, true, true, 0, 0});

    auto decide = [&](std::string_view body, av::Millis now) {
        const auto reply = ha::decode("switch.example", 200, body);
        auto power = av::Power::unknown;
        if (reply.outcome == ha::Outcome::ok) {
            if (reply.value.state == "on")
                power = av::Power::on;
            if (reply.value.state == "off")
                power = av::Power::off;
        }
        seen.switches.front().record(power, now, now);
        return av::plan(scene, seen, now, {});
    };

    const auto next = decide(R"({"entity_id":"switch.example","state":"off"})", 1);
    if (next.phase != av::Phase::send || next.command.device != av::Device::outlet ||
        next.command.slot != 0 || next.command.power != av::Power::on)
        return false;
    const auto confirmed = decide(R"({"entity_id":"switch.example","state":"on"})", 2);
    return confirmed.phase == av::Phase::ready;
}

int main() {
    return volumeStep() && switchDecision() ? 0 : 1;
}
