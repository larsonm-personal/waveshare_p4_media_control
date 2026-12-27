#include "switch_defaults.h"
#include <cstdio>

#define CHECK(test)                                                                                          \
    do {                                                                                                     \
        if (!(test)) {                                                                                       \
            std::puts("Switch defaults failed: " #test);                                                     \
            return 1;                                                                                        \
        }                                                                                                    \
    } while (false)

// This target has the same inputs as firmware. No JSON library or desktop code.
int main() {
    const auto plan = switch_plan::factoryPlan();
    CHECK(plan.switches.size() == 3 && plan.scenes.size() == 5 && plan.groups.size() == 3);
    CHECK(plan.offLeadMs == 3000 && plan.beforePowerChange.size() == 2);
    const auto& off = plan.scenes[0];
    CHECK(off.id == "off" && off.phases.before.size() == 2 && off.phases.afterRoute.empty());
    const auto& disc = plan.scenes[1];
    CHECK(disc.id == "disc" && disc.phases.before.size() == 1);
    const auto& lamp = disc.phases.before[0];
    CHECK(plan.switches.at(lamp.slot).id == "lamp" && !lamp.on && !lamp.required && !lamp.receiverOnMs);
    CHECK(plan.newSceneDefaults.afterRoute.size() == 2);
    CHECK(plan.newSceneGroups.before.empty() && plan.newSceneGroups.afterRoute.size() == 1);
    const auto& suggestion = plan.groups.at(plan.newSceneGroups.afterRoute.front());
    CHECK(suggestion.id == "audio_on" && suggestion.targets.size() == 2);
    for (unsigned i = 0; i < 2; ++i) {
        const auto& guard = plan.beforePowerChange[i];
        const auto& slot = plan.switches.at(guard.slot);
        CHECK(slot.id == (i ? "sub_b" : "sub_a") && !guard.on && guard.required);
        CHECK(plan.groups.at(guard.group).id == "audio_off" && slot.feedback == switch_plan::Feedback::state);
        CHECK(off.phases.before[i].slot == guard.slot && !off.phases.before[i].on);
        for (std::size_t n = 1; n < plan.scenes.size(); ++n) {
            const auto& phases = plan.scenes[n].phases;
            CHECK(n == 1 || phases.before.empty());
            CHECK(phases.afterRoute.size() == 2);
            const auto& on = phases.afterRoute[i];
            CHECK(on.slot == guard.slot && on.on && on.required && on.receiverOnMs == 3000);
            CHECK(plan.groups.at(on.group).label == "Audio on");
        }
    }
}
