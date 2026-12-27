#pragma once
#include <switch_targets.h>
#include <cstddef>
#include <string>
#include <map>
#include <vector>

// Resolved values shared by the desktop and firmware. No JSON or device clients.
namespace switch_plan {
enum class Provider { homeAssistant };
enum class Feedback { state };

struct Switch {
    std::string id, label;
    Provider via = Provider::homeAssistant;
    Feedback feedback = Feedback::state;
    bool guarded = false; // Receiver interlock or startup delay. Scene control only.
};

struct Group {
    std::string id, label;
    Targets targets;
};
using GroupList = std::vector<std::size_t>;
struct GroupRefs {
    GroupList before, afterRoute;
};
struct Scene {
    std::string id, label;
    Phases phases;
};
// A lighting preset has no outlet slot, power reading or receiver guard.
struct Roles {
    std::vector<Switch> switches;
    std::map<std::string, std::string> lighting; // Public role to display label.
};
struct Plan : Roles {
    std::vector<Group> groups;
    // Conditional on a receiver power change. Never an unconditional scene exit.
    Targets beforePowerChange;
    unsigned offLeadMs = 0;
    Phases newSceneDefaults;
    std::vector<Scene> scenes; // All off first, then the picker order.
    GroupRefs newSceneGroups;  // Preserve references even when several groups share an outlet.
};
} // namespace switch_plan
