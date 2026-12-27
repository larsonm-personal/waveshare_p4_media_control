#pragma once
#include "switch_plan.h"
#include <algorithm>

namespace switch_plan {
enum class PhaseError { none, conflict, delayed, guarded };
struct Expansion {
    Targets targets;
    PhaseError error = PhaseError::none;
    std::size_t slot = 0;
};

// Both JSON and the on-dial editor supply validated indices. The editor needs
// the same conflict, timing and guard checks without a JSON parser or exceptions.
inline Expansion expandPhase(const std::vector<Group>& groups, const GroupList& refs, const Targets& guard,
                             bool before) {
    Expansion result;
    for (const auto index : refs) {
        for (const auto& task : groups[index].targets) {
            const auto same = [&](const Target& other) { return other.slot == task.slot; };
            if (before && task.receiverOnMs)
                return {{}, PhaseError::delayed, task.slot};
            if (before && task.on && std::any_of(guard.begin(), guard.end(), same))
                return {{}, PhaseError::guarded, task.slot};
            auto& tasks = result.targets;
            const auto prior = std::find_if(tasks.begin(), tasks.end(), same);
            if (prior == tasks.end()) {
                tasks.push_back(task);
                continue;
            }
            if (prior->on != task.on)
                return {{}, PhaseError::conflict, task.slot};
            // Preserve first-use order and both constraints, regardless of group order.
            prior->required = prior->required || task.required;
            prior->receiverOnMs = std::max(prior->receiverOnMs, task.receiverOnMs);
        }
    }
    return result;
}
} // namespace switch_plan
