#pragma once
#include <scenes/scene_planner.h>
#include <iostream>
#include <stdexcept>
#include <tuple>

namespace {
// Run the same sequence corpus against both implementations, comparing
// every returned field including non-actionable phases and counters.
class Sequence {
    av::Policy timing;
    av::Sequence reference;
    puck::abi::Session owner{};
    sim::ScenePlanner actual{owner};
    av::Target target;
    av::Millis selected{};
    size_t count = 0;
    struct Poll {
        av::State state;
        av::Millis now{};
        std::string setting;
        av::Command waiting;
    };
    std::vector<Poll> history;
    static auto fields(const av::Decision& step) {
        auto& c = step.command;
        return std::tie(step.phase, step.remaining, step.attempt, c.device, c.power, c.input, c.setting,
                        c.slot, c.required, c.group);
    }
    static void show(const av::Decision& step) {
        const auto& c = step.command;
        std::cerr << int(step.phase) << ' ' << step.remaining << ' ' << step.attempt << ' ' << int(c.device)
                  << ' ' << int(c.power) << " [" << c.input << "] [" << c.setting << "] " << c.slot << ' '
                  << c.required << ' ' << c.group << '\n';
    }

public:
    explicit Sequence(const av::Policy& options = {}) : timing(options), reference(options) {
        actual.reset(options);
    }
    // The delegating constructor creates a fresh, non-copyable Rust owner.
    // Rebuild the test state from public events only.
    // cppcheck-suppress missingMemberCopy
    Sequence(const Sequence& other) : Sequence(other.timing) {
        start(other.target, other.selected, other.count);
        for (const auto& item : other.history)
            poll(item.state, item.now, item.setting, item.waiting);
    }
    void start(const av::Target& goal, av::Millis now, size_t slots = 0) {
        history.clear();
        target = goal;
        selected = now;
        count = slots;
        reference.start(goal, now, slots);
        actual.start(goal, now, slots);
    }
    av::Decision poll(const av::State& seen, av::Millis now, std::string_view audio = {},
                      const av::Command& waiting = {}) {
        history.push_back({seen, now, std::string(audio), waiting});
        const auto expected = reference.poll(seen, now, audio, waiting);
        const auto got = actual.poll(seen, now, audio, waiting);
        if (fields(expected) != fields(got)) {
            std::cerr << "At " << now << " ms, expected vs actual\n";
            show(expected);
            show(got);
            throw std::runtime_error("Planner mismatch");
        }
        return got;
    }
    const av::Decision& status() const { return actual.status(); }
};
} // namespace
