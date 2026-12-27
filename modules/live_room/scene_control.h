#pragma once
#include <scenes/scene_run.h>
#include <puck.h>
#include <nlohmann/json_fwd.hpp>
#include <memory>

namespace live_room {
// The live transport delivers one poll or one write receipt at a time.
// Rendering the dial never advances a scene.
class SceneControl {
public:
    bool pending() const { return run && blocked.empty() && run->pending(); }
    void select(puck::Key key, const sim::SceneSet& config, av::Millis now, const puck::OutputLog& log);
    void follow(const denon::Reading* receiver, const nlohmann::json& tv, const nlohmann::json& shield,
                const av::State& outlets, av::Millis now);
    void update(const nlohmann::json& data, const denon::Reading* receiver, av::Millis now,
                nlohmann::json& result);
    void show(puck::Face& face, const sim::SceneSet& config, av::Millis now, nlohmann::json& result) const;

private:
    std::unique_ptr<sim::SceneRun> run;
    unsigned generation = 0;
    std::string blocked, problem;
    av::Millis finished = 0;
    av::Power shieldPower = av::Power::unknown;
    void stop(std::string device, const char* reason, av::Millis now);
    void poll(const nlohmann::json& readings, const nlohmann::json& sample, const denon::Reading* reading,
              av::Millis now, nlohmann::json& result);
};
} // namespace live_room
