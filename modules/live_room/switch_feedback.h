#pragma once
#include <puck_session.hpp>
#include <sequence.h>
#include <switch_plan.h>
#include <map>
#include <string>
#include <vector>

namespace live_room {
// Reports may suppress unchanged JSON. The sample clock advances only on
// actual reads, including the ones that confirm exactly the same state.
class SwitchFeedback {
    using Roles = std::vector<switch_plan::Switch>;
    std::map<std::string, av::Reading<av::Power>> latest;

public:
    std::vector<uint32_t> accept(puck::abi::Session& session, const Roles& roles,
                                 const std::vector<PkObservation>& samples, uint64_t generation,
                                 av::Millis now) {
        latest.clear();
        std::vector<uint32_t> power;
        if (samples.empty() ||
            puck::abi::observations(session, now, generation, samples, power) != PK_STATUS_OK)
            return {};
        for (size_t i = 0; i < samples.size(); ++i) {
            const auto& item = samples[i];
            if (item.slot < roles.size() && power[i] != PK_POWER_UNKNOWN)
                latest[roles[item.slot].id].record(power[i] == PK_POWER_ON ? av::Power::on : av::Power::off,
                                                   item.started_ms, now);
        }
        return power;
    }

    // A page edit can reorder roles while preserving the device connection.
    // Never transfer feedback by old index or renew it on a redraw.
    void bind(av::State& state, const Roles& roles) const {
        state.switches.assign(latest.empty() ? 0 : roles.size(), {});
        for (size_t i = 0; i < state.switches.size(); ++i) {
            const auto it = latest.find(roles[i].id);
            if (it != latest.end())
                state.switches[i] = it->second;
        }
    }
};
} // namespace live_room
