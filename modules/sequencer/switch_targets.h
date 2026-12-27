#pragma once
#include <cstddef>
#include <vector>

// The caller assigns switch slots and group IDs. The sequencer needs no device registry.
namespace switch_plan {
struct Target {
    std::size_t slot;
    bool on;
    bool required;
    unsigned receiverOnMs;
    std::size_t group; // First group requesting this state, for diagnostics.
};

using Targets = std::vector<Target>;

struct Phases {
    Targets before, afterRoute;
};
} // namespace switch_plan
