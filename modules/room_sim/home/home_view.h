#pragma once
#include "buttons.h"
#include "scenes/scene_run.h"

namespace sim {
// The larger displays can show these details alongside the dial.
struct HomeStatus {
    std::string input, status, note, audioSummary;
    const char* tv = "Unknown";
    const char* playback = "None";
    bool hasInput = false;
    std::string publicInput() const { return hasInput ? publicRoute(input) : input; }
};

ButtonState buttonState(const SceneRun& run, const denon::Reading& receiver, av::Millis now);
const char* switchReading(const SceneRun& run, std::size_t slot, av::Millis now);
HomeStatus showHome(puck::Face& face, const SceneRun& run, const std::vector<SceneTarget>& choices,
                    const denon::Reading& receiver, av::Millis now, const Buttons& buttons);
} // namespace sim
