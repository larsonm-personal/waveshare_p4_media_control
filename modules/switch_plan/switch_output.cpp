#include "switch_config.h"
#include <iomanip>
#include <ostream>

namespace switch_plan {
void preview(const Plan& plan, std::ostream& out) {
    auto show = [&](const char* phase, const Targets& tasks) {
        for (const auto& task : tasks) {
            const auto& slot = plan.switches[task.slot];
            const auto& group = plan.groups[task.group];
            out << "  " << phase << " / " << group.label << " / " << slot.label << " (" << slot.id << ") "
                << (task.on ? "on" : "off") << " / " << (task.required ? "required" : "optional");
            if (task.receiverOnMs)
                out << " / receiver on for " << task.receiverOnMs << " ms";
            out << '\n';
        }
    };
    auto phases = [&](const Phases& p) {
        if (p.before.empty() && p.afterRoute.empty())
            out << "  No switch requests\n";
        show("Before", p.before);
        show("After route", p.afterRoute);
    };
    out << "Offline switch preview. No equipment commands.\n";
    out << plan.switches.size() << " Home Assistant " << (plan.switches.size() == 1 ? "switch" : "switches")
        << " with state feedback\n";
    if (!plan.beforePowerChange.empty()) {
        out << "\nReceiver guard / " << plan.offLeadMs << " ms off before standby\n";
        show("Before power change", plan.beforePowerChange);
    }
    out << "\nNew scene template (receiver on)\n";
    phases(plan.newSceneDefaults);
    for (const auto& scene : plan.scenes) {
        out << '\n' << scene.label << " (" << scene.id << ")\n";
        phases(scene.phases);
    }
}

// Emit only resolved public values. A firmware build needs switch_plan.h
// and the generated header, with no parser or second set of rules.
void writeHeader(const Plan& plan, std::ostream& out) {
    out << "#pragma once\n#include \"switch_plan.h\"\n\n";
    writeDefinition(plan, out);
}

void writeDefinition(const Plan& plan, std::ostream& out) {
    auto targets = [&](const Targets& tasks) {
        out << '{';
        for (const auto& t : tasks)
            out << '{' << t.slot << ',' << t.on << ',' << t.required << ',' << t.receiverOnMs << ','
                << t.group << "},";
        out << '}';
    };
    auto phases = [&](const Phases& p) {
        out << '{';
        targets(p.before);
        out << ',';
        targets(p.afterRoute);
        out << '}';
    };
    out << "namespace switch_plan {\ninline Plan factoryPlan() {\n    return {\n        {{\n";
    for (const auto& slot : plan.switches) {
        out << "            {" << std::quoted(slot.id) << ',' << std::quoted(slot.label);
        if (slot.guarded)
            out << ", Provider::homeAssistant, Feedback::state, true";
        out << "},\n";
    }
    out << "        },{";
    for (const auto& [id, label] : plan.lighting)
        out << "{" << std::quoted(id) << ',' << std::quoted(label) << "},";
    out << "}}, {\n";
    for (const auto& group : plan.groups) {
        out << "            {" << std::quoted(group.id) << ',' << std::quoted(group.label) << ',';
        targets(group.targets);
        out << "},\n";
    }
    out << "        },\n        ";
    targets(plan.beforePowerChange);
    out << ", " << plan.offLeadMs << ",\n        ";
    phases(plan.newSceneDefaults);
    out << ",\n        {\n";
    for (const auto& scene : plan.scenes) {
        out << "            {" << std::quoted(scene.id) << ',' << std::quoted(scene.label) << ',';
        phases(scene.phases);
        out << "},\n";
    }
    out << "        },\n        {{";
    for (auto group : plan.newSceneGroups.before)
        out << group << ',';
    out << "},{";
    for (auto group : plan.newSceneGroups.afterRoute)
        out << group << ',';
    out << "}}\n    };\n}\n} // namespace switch_plan\n";
}
} // namespace switch_plan
