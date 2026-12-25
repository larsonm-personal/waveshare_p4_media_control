#include "mock_equipment.h"

namespace sim {
using av::Power;
using av::Device;
MockEquipment::MockEquipment(const av::Target& t)
    : tv(t.tv == av::Goal::on ? Power::on : Power::off),
      a(t.sound ? Power::on : Power::off), b(a) {
    avr.zone.power = t.receiver == av::Goal::on ? denon::Power::on : denon::Power::standby;
    avr.zone.listeningMode = "Auto";
    avr.signal.emplace();
    avr.signal->dynamicEq = true;
    avr.signal->dynamicVolume = denon::DynamicVolume::off;
    chooseInput(t.input.empty() ? "AUX1" : t.input);
}

void MockEquipment::chooseInput(const std::string& input) {
    avr.zone.input = input;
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
    if (auto sound = std::get_if<denon::SoundMode>(&audio)) avr.zone.listeningMode = denon::name(*sound);
    if (auto c = std::get_if<denon::Compression>(&audio)) avr.signal->compression = *c;
    if (auto v = std::get_if<denon::DynamicVolume>(&audio)) avr.signal->dynamicVolume = *v;
    if (auto eq = std::get_if<denon::SetDynamicEq>(&audio)) avr.signal->dynamicEq = eq->enabled;
    if (auto l = std::get_if<denon::SetLoudness>(&audio)) avr.signal->loudness = l->enabled;
}

void MockEquipment::setPlugTest(PlugTest test) {
    mode = test;
    if (mode == PlugTest::stuck) b = Power::on;
}

void MockEquipment::cyclePlug() {
    switch (mode) {
    case PlugTest::normal: mode = PlugTest::slow; break;
    case PlugTest::slow: mode = PlugTest::offline; break;
    case PlugTest::offline: setPlugTest(PlugTest::stuck); break;
    case PlugTest::stuck: mode = PlugTest::normal; break;
    }
}

void MockEquipment::submit(const av::Command& command, av::Millis now) {
    // A retry must not postpone an already scheduled response.
    if (pending.device == command.device && pending.setting == command.setting) return;
    pending = command;
    due = now + 125;
    if (command.device == Device::subB && mode == PlugTest::slow) due = now + 2000;
    if (command.device == Device::input && denon::inputFromName(command.input) == denon::Input::cableSat) due = now + 750;
}

void MockEquipment::submitAudio(const av::Command& command, const denon::Command& value, av::Millis now) {
    audio = value;
    submit(command, now);
}

void MockEquipment::read(av::State& seen, av::Millis now) {
    if (now >= due) {
        switch (pending.device) {
        case Device::receiver:
            avr.zone.power = pending.power == Power::on ? denon::Power::on : denon::Power::standby;
            break;
        case Device::tv: tv = pending.power; break;
        case Device::input: chooseInput(pending.input); break;
        case Device::audio: applyAudio(); break;
        case Device::subA: a = pending.power; break;
        case Device::subB:
            if (mode != PlugTest::stuck) b = pending.power;
            break;
        default: break;
        }
        pending = {};
    }
    const bool on = avr.zone.power == denon::Power::on;
    seen.receiver.record(on ? Power::on : Power::off, now, now);
    seen.tv.record(tv, now, now);
    seen.input.record(on ? avr.zone.input : "", now, now);
    seen.subA.record(a, now, now);
    seen.subB.record(mode == PlugTest::offline ? Power::unknown : b, now, now);
}
} // namespace sim
