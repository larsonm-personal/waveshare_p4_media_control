#pragma once
#include "dashboard.h"
#include "mock_equipment.h"
#include <array>
#include <optional>
#include <vector>
#include <nlohmann/json_fwd.hpp>

namespace sim {
using puck::Key;
using puck::Millis;
using puck::Power;
using puck::Scene;
using puck::Screen;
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
std::string deviceName(const av::Command& command);

class Room {
public:
    explicit Room(Config config);
    // A headless rehearsal selects a target directly and ticks the same worker.
    void select(Scene scene, Millis now);
    void setPlugTest(MockEquipment::PlugTest test) { devices.setPlugTest(test); }
    const av::Decision& decision() const { return worker.status(); }
    void update(Millis now);
    void press(Key key, Millis now);
    void blank() { if (power.screen == Screen::awake) power.screen = Screen::dark; }
    void turn(int steps, Millis now);
    void cyclePlug(Millis now);
    void retry(Millis now);
    Dashboard snapshot(Millis now) const;

    const av::State& seen() const { return equipment; }
    const denon::Reading& receiver() const { return devices.receiver(); }
    Screen screen() const { return power.screen; }
    bool menuOpen() const { return menu; }
    bool canTurnOff() const { return target != Scene::off; }
private:
    bool routeConfirmed(Millis now) const;
    puck::Controls controls(Millis now) const;
    void showTransition(Dashboard& d, Millis now) const;
    Scene player() const { return config.forScene(target).playback; }

    Config config;
    av::Sequence worker;
    MockEquipment devices;
    av::State equipment;
    Power power;
    Scene target = Scene::off;
    Scene attached = Scene::off;
    puck::Playback playback;
    bool menu = true, muted = false;
    int halfDb = -64, track = 0;
};
} // namespace sim
