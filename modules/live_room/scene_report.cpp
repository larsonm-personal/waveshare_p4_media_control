#include "scene_report.h"
#include <nlohmann/json.hpp>

namespace live_room {
using Json = nlohmann::json;
using namespace av;

// The scene report travels only with a poll. Build it from typed readings
// after expiry checks, never from the log, role names or raw device payloads.
Json sceneSample(const State& seen, const Target& target, Power shield, Millis now) {
    Json sample = {{"denon", sim::powerName(seen.receiver.at(now))},
                   {"tv", sim::powerName(seen.tv.at(now))},
                   {"shield", sim::powerName(shield)},
                   {"switches", Json::array()}};
    for (const auto& outlet : seen.switches)
        sample["switches"].push_back(sim::powerName(outlet.at(now)));
    const auto match = [](const auto& actual, const auto& expected) {
        return actual.empty() ? "unknown" : actual == expected ? "match" : "different";
    };
    if (!target.input.empty())
        sample["denon_input"] =
            match(seen.receiver.at(now) == Power::on ? seen.input.at(now) : "", target.input);
    if (!target.tvInput.empty()) {
        const auto source = seen.activeTvSource(now);
        sample["tv_input"] = source.app ? "app" : match(source.input, target.tvInput);
    }
    return sample;
}

static const char* phaseName(Phase phase) {
    switch (phase) {
    case Phase::ready:
        return "ready";
    case Phase::send:
        return "request";
    case Phase::confirming:
        return "confirming";
    case Phase::missing:
        return "missing";
    case Phase::settling:
        return "settling";
    case Phase::lead:
        return "lead";
    case Phase::finishing:
        return "finishing";
    case Phase::skipped:
        return "skipped";
    case Phase::failed:
        return "failed";
    }
    return "unknown";
}

Json sceneDecision(const sim::SceneHost& run, Power shield, Millis now) {
    // The worker can invalidate samples that predate an accepted write.
    auto sample = sceneSample(run.seen(), run.target().equipment, shield, now);
    const auto& step = run.status();
    const auto& cmd = step.command;
    sample["phase"] = phaseName(step.phase);
    if (step.remaining)
        sample["remaining_ms"] = step.remaining;
    if (step.attempt) {
        sample["attempt"] = step.attempt;
        sample["max_attempts"] = run.maxAttempts();
    }
    if (cmd.power != Power::unknown)
        sample["goal"] = sim::powerName(cmd.power);
    switch (cmd.device) {
    case Device::receiver:
        sample["subject"] = "denon";
        break;
    case Device::input:
        sample["subject"] = "denon_input";
        break;
    case Device::audio:
        sample["subject"] = "denon_audio";
        break;
    case Device::tv:
        sample["subject"] = "tv";
        break;
    case Device::tvInput:
        sample["subject"] = "tv_input";
        break;
    case Device::outlet:
        sample["subject"] = "switch";
        sample["switch"] = cmd.slot + 1;
        if (sim::staleSwitch(step, run.seen(), now))
            sample["stale"] = true;
        break;
    case Device::none:
        break;
    }
    return sample;
}
} // namespace live_room
