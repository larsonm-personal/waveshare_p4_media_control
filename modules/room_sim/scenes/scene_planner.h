#pragma once
#include <puck_transport.hpp>
#include "home/home_source.h"
#include "home/equipment_actions.h"
#include <memory>

namespace sim {
struct ScenePoll;
PkComparison compareGoals(const av::Policy& policy, const SceneTarget& scene, const av::State& seen,
                          const denon::Reading& receiver, av::Millis now);
// The resolved plan, names and readings have native owners. Rust owns all
// clocks, attempts, entry retirement, guard checks and audio decisions.
class ScenePlanner final {
public:
    ScenePlanner()
        : rehearsal(std::make_unique<puck::abi::Session>(PK_MODE_DOCUMENTS)), session(*rehearsal) {}
    explicit ScenePlanner(puck::abi::Session& owner) : session(owner) {}
    ~ScenePlanner();
    void reset(const av::Policy& options);
    void start(const av::Target& target, av::Millis now, size_t settings = 0);
    av::Decision poll(const sim::ScenePoll& state);
    const av::Decision& status() const { return current; }
    av::Decision poll(const av::State& seen, av::Millis now, std::string_view audio = {},
                      const av::Command& waiting = {});

private:
    uint32_t decide(uint32_t phase, av::Millis now, const PkScene& request, PkDecision& result);
    void cancel();
    unsigned name(std::string_view text);
    av::Decision advance(const av::State& seen, av::Millis now, std::string_view audio,
                         const av::Command& waiting, const sim::ScenePoll* context);
    std::unique_ptr<puck::abi::Session> rehearsal;
    puck::abi::Session& session;
    std::vector<PkSwitch> guard, before, after;
    puck::abi::Records<PkSeen> outlets;
    std::vector<std::string> names;
    std::string input, port;
    PkPlan plan{};
    av::Decision current;
    uint64_t run{};
};
} // namespace sim
