#include "accessory_buttons.h"

namespace sim {
using av::Millis;
using av::Power;
using puck::OutputLog;

void AccessoryButtons::configure(const av::Policy& timing) {
    goal.reset();
    worker = av::Sequence(timing);
    limit = timing.maxAttempts;
}

bool AccessoryButtons::press(const equipment_button::Accessory& action, size_t slot, Millis now) {
    if (goal && goal->slot == slot && goal->action.on == action.on)
        return false;
    goal = Binding{action, slot};
    written = false;
    av::Target target;
    target.switches.before.push_back({slot, action.on, true, 0, 0});
    worker.start(std::move(target), now);
    return true;
}

bool AccessoryButtons::matches(const av::State& seen, Millis now) const {
    return goal && seen.outlet(goal->slot).at(now) == (goal->action.on ? Power::on : Power::off);
}

std::string AccessoryButtons::description() const {
    return "HA " + role() + (goal->action.on ? " on" : " off");
}

av::Decision AccessoryButtons::poll(const av::State& seen, Millis now, const av::Command& waiting,
                                    const OutputLog& log) {
    const auto step = worker.poll(seen, now, {}, waiting);
    if (step.phase == av::Phase::ready) {
        log.line(now, description() + (written ? " confirmed" : " already set"));
        goal.reset();
    } else if (step.phase == av::Phase::failed) {
        cancel(now, log, "Timed out");
    }
    return step;
}

void AccessoryButtons::sent(Millis now, const OutputLog& log, const char* channel, bool lost) {
    written = true;
    const auto attempt = worker.status().attempt;
    std::string prefix;
    if (attempt > 1)
        prefix = "Retry " + std::to_string(attempt - 1) + "/" + std::to_string(limit - 1) + ". ";
    log.line(now, prefix + "Sent " + description() + " via " + channel + (lost ? ". Reply lost" : ""));
}

void AccessoryButtons::cancel(Millis now, const OutputLog& log, const char* reason) {
    if (goal)
        log.line(now, description() + " stopped. " + reason);
    goal.reset();
}
} // namespace sim
