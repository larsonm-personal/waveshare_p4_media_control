#pragma once
#include <scenes/scene_run.h>
#include <nlohmann/json_fwd.hpp>

namespace live_room {
// Only the scene worker decides what is current and whether to send a command.
nlohmann::json sceneSample(const av::State& seen, const av::Target& target, av::Power shield, av::Millis now);
nlohmann::json sceneDecision(const sim::SceneHost& run, av::Power shield, av::Millis now);
} // namespace live_room
