#pragma once
#include <sequence.h>
#include <denon/avr.h>

namespace sim {
// The mock has its own physical state. Only read() supplies observations.
class MockEquipment {
public:
    enum class PlugTest { normal, slow, offline, stuck };
    explicit MockEquipment(const av::Target& initial);
    void submit(const av::Command& command, av::Millis now);
    void submitAudio(const av::Command& command, const denon::Command& value, av::Millis now);
    const denon::Reading& receiver() const { return avr; }
    void cancel() { pending = {}; }
    void read(av::State& seen, av::Millis now);
    void setPlugTest(PlugTest test);
    void cyclePlug();
    PlugTest test() const { return mode; }
private:
    PlugTest mode = PlugTest::normal;
    void chooseInput(const std::string& input);
    void applyAudio();
    av::Power tv, a, b;
    denon::Reading avr{};
    denon::Command audio{};
    av::Command pending;
    av::Millis due = 0;
};
} // namespace sim
