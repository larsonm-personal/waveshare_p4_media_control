#pragma once
#include <equipment_button.h>
#include <output_log.h>
#include <sequence.h>

namespace sim {
// A manual accessory request uses the scene worker with exactly one outlet goal.
// The adapter supplies private links and fresh readings. Only public roles reach here.
class AccessoryButtons {
public:
    void configure(const av::Policy& timing);
    bool press(const equipment_button::Accessory& action, size_t slot, av::Millis now);
    bool pending() const { return goal.has_value(); }
    const std::string& role() const { return goal->action.target; }
    bool matches(const av::State& seen, av::Millis now) const;
    av::Decision poll(const av::State& seen, av::Millis now, const av::Command& waiting,
                      const puck::OutputLog& log);
    void sent(av::Millis now, const puck::OutputLog& log, const char* channel, bool lost = false);
    void cancel(av::Millis now, const puck::OutputLog& log, const char* reason);

private:
    struct Binding {
        equipment_button::Accessory action;
        size_t slot = 0;
    };
    std::optional<Binding> goal;
    av::Sequence worker;
    unsigned limit = 0;
    bool written = false;
    std::string description() const;
};
} // namespace sim
