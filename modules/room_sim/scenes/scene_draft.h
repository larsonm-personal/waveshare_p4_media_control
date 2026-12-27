#pragma once
#include "scene_target.h"
#include <switch_phase.h>
#include <functional>
#include <string_view>

namespace sim {
// A draft borrows an existing receiver-on route and its audio preferences.
// Only the first choice seeds the two switch lists. An empty list is an edit.
class SceneDraft {
public:
    enum class Result { ready, saved, exported, failed };
    using Save = std::function<Result(const SceneSet&, const SceneDraft&)>;

    bool started() const { return source != 0; }
    std::size_t sourceIndex() const { return source; }
    const std::string& id() const { return draftId; }
    const std::string& label() const { return draftLabel; }
    const switch_plan::GroupList& groups(bool before) const { return before ? refs.before : refs.afterRoute; }
    bool choose(const SceneSet& room, std::size_t index);
    switch_plan::PhaseError canAdd(const SceneSet& room, bool before, std::size_t group) const;
    bool toggle(const SceneSet& room, bool before, std::size_t group);
    SceneTarget target(const SceneSet& room) const;
    // The host supplies the public JSON prefix for sourceIndex().
    std::string json(const SceneSet& room, std::string_view prefix) const;

private:
    std::size_t source = 0;
    std::string draftId, draftLabel;
    switch_plan::GroupRefs refs;
};
} // namespace sim
