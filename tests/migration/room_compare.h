#pragma once
#include <scenes/scene_run.h>
// The host owns the session until after the runner has gone out of scope.
class Runner final : private puck::abi::Session, public sim::SceneRun {
public:
    Runner(const sim::SceneSet& room, puck::OutputLog log)
        : sim::SceneRun(room, std::move(log), false,
                        std::make_unique<sim::ScenePlanner>(static_cast<puck::abi::Session&>(*this))) {}
};
