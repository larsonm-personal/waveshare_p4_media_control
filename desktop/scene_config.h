#pragma once
#include "puck.h"
#include <denon/avr.h>
#include <sequence.h>
#include <array>
#include <optional>
#include <vector>
#include <nlohmann/json_fwd.hpp>

namespace sim {
using puck::Millis;
using puck::Scene;
using puck::Settings;
using Json = nlohmann::json;

struct AudioTarget {
    std::string label;
    denon::Command value;
};
struct SceneTarget {
    av::Target equipment;
    Scene playback;
    std::vector<AudioTarget> audio{};
};
struct Config {
    Settings policy;
    av::Timing timing;
    Scene initial;
    std::array<SceneTarget, 5> targets;
    const SceneTarget& forScene(Scene scene) const {
        return targets[static_cast<size_t>(scene)];
    }
};
Config parseConfig(const Json& doc);
std::optional<Scene> sceneFromKey(const std::string& key);

// Project only the simulator's settings. Connections belong to the observers.
Json sceneSettings(const Json& doc);
Json shareableSettings(const Json& doc);
Json replaceScenes(Json local, const Json& settings);
} // namespace sim
