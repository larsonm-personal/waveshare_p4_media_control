#include "lighting_buttons.h"

namespace sim {
const char* LightingButtons::blocked(const std::string& role, bool online) const {
    return !active.empty() ? "Sending" : !linked.count(role) ? "No link" : !online ? "Offline" : nullptr;
}

void LightingButtons::press(const std::string& role, puck::Millis now, const puck::OutputLog& log) {
    active = role;
    until = 0;
    log.line(now, "Request HA lighting scene " + active);
}

void LightingButtons::finish(Result result, puck::Millis now, const puck::OutputLog& log) {
    if (active.empty())
        return;
    const char* outcome = result == Result::accepted  ? "accepted"
                          : result == Result::refused ? "refused"
                                                      : "uncertain";
    log.line(now, "HA lighting scene " + active + " " + outcome +
                      (result == Result::uncertain ? ". No retry" : ""));
    notice = std::string("Lights ") + outcome;
    until = now + 2500;
    active.clear();
}
} // namespace sim
