#pragma once
#include <puck.h>
#include "scenes/scene_target.h"
#include <output_log.h>
#include <volume.h>

namespace sim {

// Shared Home controls. The dial owns the target and the receiver supplies
// observations. The hosts only route gestures, ticks and screen state.
class HomeVolume {
public:
    explicit HomeVolume(DemoVolume range) : range(range), dial({range.minDb, range.maxDb}) {}
    // A missing zone ends the session. A pending read only delays observation.
    std::optional<volume::Command> update(const denon::Zone* zone, bool levelAvailable, puck::Screen screen,
                                          av::Millis now, const puck::OutputLog& log);
    void turn(int steps, bool waking, av::Millis now, const puck::OutputLog& log);
    void toggleMute(av::Millis now);
    void show(puck::Face& face) const;
    bool pending() const { return !input.empty() && (!dial.confirmed() || dial.pending()); }

private:
    DemoVolume range;
    volume::Dial dial;
    std::string input;
};
} // namespace sim
