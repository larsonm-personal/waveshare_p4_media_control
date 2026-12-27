#include "scene_draft.h"
#include <algorithm>

namespace sim {
using namespace switch_plan;

bool SceneDraft::choose(const SceneSet& room, std::size_t index) {
    if (!index || index >= room.targets.size() || room.targets[index].equipment.receiver != av::Goal::on)
        return false;
    if (!started()) {
        refs = room.newSceneGroups;
        draftId = "draft";
        auto taken = [&](const SceneTarget& scene) { return scene.id == draftId; };
        for (int n = 2; std::any_of(room.targets.begin(), room.targets.end(), taken); ++n)
            draftId = "draft_" + std::to_string(n);
    }
    source = index;
    const auto& sourceLabel = room.targets[source].label;
    draftLabel = sourceLabel.size() <= 58 ? sourceLabel + " draft" : "Scene draft";
    return true;
}

PhaseError SceneDraft::canAdd(const SceneSet& room, bool before, std::size_t group) const {
    auto proposed = groups(before);
    proposed.push_back(group);
    return expandPhase(room.groups, proposed, room.timing.guard, before).error;
}

bool SceneDraft::toggle(const SceneSet& room, bool before, std::size_t group) {
    auto& chosen = before ? refs.before : refs.afterRoute;
    const auto it = std::find(chosen.begin(), chosen.end(), group);
    if (it != chosen.end())
        chosen.erase(it);
    else {
        if (canAdd(room, before, group) != PhaseError::none)
            return false;
        chosen.push_back(group);
    }
    return true;
}

std::string SceneDraft::json(const SceneSet& room, std::string_view prefix) const {
    std::string result(prefix);
    for (bool before : {true, false}) {
        result += before ? ",\"before\":[" : ",\"after_route\":[";
        const auto& selected = groups(before);
        for (std::size_t i = 0; i < selected.size(); ++i) {
            if (i)
                result += ',';
            // The switch resolver restricts identifiers to [a-z0-9_-].
            result += '"' + room.groups[selected[i]].id + '"';
        }
        result += ']';
    }
    result += '}';
    return result;
}

SceneTarget SceneDraft::target(const SceneSet& room) const {
    auto result = room.targets[source];
    result.id = draftId;
    result.label = draftLabel;
    auto& actions = result.equipment.switches;
    actions.before = expandPhase(room.groups, refs.before, room.timing.guard, true).targets;
    actions.afterRoute = expandPhase(room.groups, refs.afterRoute, room.timing.guard, false).targets;
    return result;
}
} // namespace sim
