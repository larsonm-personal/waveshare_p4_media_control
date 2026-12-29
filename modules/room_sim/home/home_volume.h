#pragma once
#include <puck.h>
#include "scenes/scene_target.h"
#include <output_log.h>
#include <puck_session.hpp>

namespace sim {

// Shared Home controls. The dial owns the target and the receiver supplies
// observations. The hosts only route gestures, ticks and screen state.
class HomeVolume {
public:
    HomeVolume(puck::abi::Session& owner, DemoVolume range) : controller(&owner), range(range) { select(); }
    // A missing zone ends the session. A pending read only delays observation.
    std::optional<denon::Command> update(const denon::Zone* zone, bool levelAvailable, puck::Screen screen,
                                         av::Millis now, const puck::OutputLog& log);
    void turn(int steps, bool waking, av::Millis now, const puck::OutputLog& log);
    void toggleMute(av::Millis now);
    void show(puck::Face& face) const;
    bool pending() const { return !input.empty() && (!dial.seen || dial.pending); }

private:
    void select();
    puck::abi::Session* controller;
    DemoVolume range;
    puck::abi::Adjustment dial;
    std::string input;
};
} // namespace sim
