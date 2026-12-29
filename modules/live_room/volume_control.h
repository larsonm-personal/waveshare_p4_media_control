#pragma once
#include "level_evidence.h"
#include <output_log.h>
#include <puck_session.hpp>
#include <nlohmann/json_fwd.hpp>

namespace live_room {
// The receiver and displayed snapshot stay native. The controller owns the
// pending goal, age, limit, read retries, operation IDs and terminal decision.
class VolumeControl {
public:
    explicit VolumeControl(puck::abi::Session& owner) : session(owner) {}
    void handle(const nlohmann::json& data, nlohmann::json& result, const denon::Reading* reading,
                std::optional<double> ceiling, puck::Millis now, const puck::OutputLog& log);
    void reset(puck::Millis now);
    void supply(puck::Millis start, puck::Millis received, const LevelEvidence* result,
                uint64_t generation = 1) {
        source = generation;
        sample = start;
        receipt = received;
        evidence = result;
    }
    PkTicket ticket() const { return current; }
    bool due(puck::Millis now) const { return current.operation && now >= current.deadline_ms; }

private:
    puck::abi::Session& session;
    PkTicket current{};
    uint64_t source = 1;
    denon::Zone before;
    std::optional<puck::Millis> sample, receipt;
    const LevelEvidence* evidence = nullptr;
    double targetDb{};
    bool targetMute{};
};
} // namespace live_room
