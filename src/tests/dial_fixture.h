#pragma once
#include "surface.h"
#include <demo_dial.h>

namespace dial_test {
// Raw emulator commands and a RAM surface around the same dial as the board.
class Dial {
public:
    explicit Dial(puck::OutputLog output = {}, sim::MockPlayer::Clock clock = sim::MockPlayer::Clock::fixed,
                  puck::DisplayStore* storage = nullptr, sim::DemoDial::DraftOutput exportDraft = nullptr);
    void command(const char* line);
    void enableNetworkInfo() {
        model.face.network.emplace();
        model.face.syncSettings();
    }
    const puck::Face& state() const { return model.face; }
    const av::Decision& decision() const { return model.worker.status(); }
    bool pending() const {
        return model.worker.pending() || model.worker.goals.receiver.pending() || model.level.pending() ||
               reading();
    }
    const sim::Switches& switches() const { return model.defaults.switches; }
    std::size_t testSwitch() const { return model.devices.testSwitch(); }
    const char* phase() const;
    const char* source() const;
    const char* page() const;
    unsigned revision() const { return screen.revision(); }
    static constexpr int side = Surface::side;
    const uint16_t* pixels() const { return screen.pixels(); }

private:
    bool reading() const;
    void retryTest(std::string_view argument);

    puck::Millis now = 0;
    sim::DemoDial model;
    Surface::Frame frame{};
    Surface screen;
    bool touched = false;
};
} // namespace dial_test
