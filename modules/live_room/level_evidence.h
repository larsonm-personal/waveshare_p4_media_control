#pragma once
#include <puck_session.hpp>

namespace live_room {
// Exact result of one worker job. A later background poll can replace the
// dashboard reading, but never this evidence. All times use the board clock.
struct LevelEvidence {
    uint64_t operation{}, receipt{}, started{}, received{};
    puck::abi::LevelSample sample{};
    uint64_t source{};
};
} // namespace live_room
