#pragma once
#include "scene_target.h"

namespace sim {
struct GoalPreview {
    std::string phase, property, expected, observed;
    std::optional<bool> matches;
    std::string note;
};

// Compare one snapshot. Never select the scene, advance a timer or touch a transport.
std::vector<GoalPreview> previewScene(const SceneSet& room, const SceneTarget& target, const av::State& seen,
                                      const denon::Reading& receiver, av::Millis now);
} // namespace sim
