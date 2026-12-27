#pragma once
#include "codec_rule.h"
#include <denon/avr.h>
#include <media.h>
#include <sequence.h>
#include <switch_plan.h>
#include <utility>
#include <vector>

namespace sim {
struct AudioTarget {
    std::string label;
    denon::Command value;
};
struct SceneTarget {
    std::string id, label;
    av::Target equipment;
    puck::Scene playback = puck::Scene::off;
    std::vector<AudioTarget> audio{};
    std::optional<CodecRule> codecRule{};
};

struct DemoVolume {
    double minDb = -80, maxDb = 0;
};

enum class SwitchLink { unlinked, linked, invalid };

struct SceneSet : switch_plan::Roles {
    av::Policy timing;
    DemoVolume volume;
    std::vector<switch_plan::Group> groups;
    switch_plan::Phases newSceneDefaults;
    switch_plan::GroupRefs newSceneGroups;
    // Display only. A compiled public plan has no private assignments.
    std::vector<SwitchLink> switchLinks;
    // Index zero is the center action. The remaining entries are in picker order.
    std::vector<SceneTarget> targets;
    std::size_t initial = 0;

    // The JSON reader and compiled firmware supply the same resolved plan.
    void setPlan(switch_plan::Plan plan) {
        switches = std::move(plan.switches);
        lighting = std::move(plan.lighting);
        groups = std::move(plan.groups);
        newSceneDefaults = std::move(plan.newSceneDefaults);
        newSceneGroups = std::move(plan.newSceneGroups);
        switchLinks.clear();
        timing.guard = std::move(plan.beforePowerChange);
        timing.offLead = plan.offLeadMs;
        targets.clear();
        targets.reserve(plan.scenes.size());
        for (auto& scene : plan.scenes) {
            auto& target = targets.emplace_back();
            target.id = std::move(scene.id);
            target.label = std::move(scene.label);
            target.equipment.switches = std::move(scene.phases);
        }
        auto& off = targets.front();
        off.label = "Off";
        off.equipment.receiver = off.equipment.tv = av::Goal::off;
    }
};

// Apply the mode first. It changes which remaining controls are available.
struct AudioOption {
    const char* key;
    const char* label;
};
inline constexpr AudioOption audioOptions[] = {{"mode", "Sound mode"},
                                               {"loudness", "Loudness"},
                                               {"compression", "Compression"},
                                               {"dynamic-eq", "Dynamic EQ"},
                                               {"dynamic-volume", "Dynamic Volume"}};
} // namespace sim
