#include "scene_preview.h"
#include "scene_run.h"
#include <utility>

namespace sim {
namespace {
const char* level(bool on) {
    return on ? "on" : "off";
}

GoalPreview power(const std::string& phase, const std::string& name, bool on,
                  const av::Reading<av::Power>& reading, av::Millis now) {
    const auto value = reading.at(now);
    if (value == av::Power::unknown)
        return {phase, name, level(on), "unknown", {}, reading.expired(now) ? "stale" : "no reading"};
    const bool actual = value == av::Power::on;
    return {phase, name, level(on), level(actual), on == actual, {}};
}

// Only call after matches() reports that this setting is available.
std::string audioReading(const denon::Command& setting, const denon::Reading& receiver) {
    if (std::holds_alternative<denon::SoundMode>(setting))
        return receiver.zone.listeningMode;
    const auto& signal = *receiver.signal;
    if (std::holds_alternative<denon::Compression>(setting))
        return denon::name(*signal.compression);
    if (std::holds_alternative<denon::DynamicVolume>(setting))
        return denon::name(*signal.dynamicVolume);
    if (std::holds_alternative<denon::SetDynamicEq>(setting))
        return level(*signal.dynamicEq);
    return level(*signal.loudness);
}
} // namespace

std::vector<GoalPreview> previewScene(const SceneSet& room, const SceneTarget& target, const av::State& seen,
                                      const denon::Reading& receiver, av::Millis now) {
    std::vector<GoalPreview> rows;
    const auto& goals = target.equipment;
    const auto switches = [&](const char* phase, const switch_plan::Targets& tasks) {
        for (const auto& task : tasks) {
            auto row = power(phase, room.switches.at(task.slot).id, task.on, seen.outlet(task.slot), now);
            if (!task.required)
                row.note += row.note.empty() ? "optional" : ", optional";
            rows.push_back(std::move(row));
        }
    };
    switches("before", goals.switches.before);
    const auto compared = compareGoals(room.timing, target, seen, receiver, now);
    if (compared.guard)
        switches("power guard", room.timing.guard);
    if (goals.receiver != av::Goal::leave)
        rows.push_back(power("route", "receiver.power", goals.receiver == av::Goal::on, seen.receiver, now));
    if (goals.tv != av::Goal::leave)
        rows.push_back(power("route", "tv.power", goals.tv == av::Goal::on, seen.tv, now));

    if (!goals.input.empty()) {
        const auto input = compared.input_current ? PlayerRoutes::key(seen.input.at(now)) : std::string{};
        GoalPreview row{"route", "receiver.input", publicRoute(goals.input), publicRoute(input), {}, {}};
        if (input.empty())
            row.note = seen.input.expired(now) ? "stale" : "no active input";
        else
            row.matches = bool(compared.input_matches);
        rows.push_back(std::move(row));
    }
    if (!goals.tvInput.empty()) {
        const auto tv = seen.activeTvSource(now);
        GoalPreview row{"route", "tv.input", goals.tvInput, "unknown", {}, {}};
        if (tv.app || !tv.input.empty()) {
            row.observed = tv.app ? "TV app" : tv.input;
            row.matches = bool(compared.port_matches);
        }
        if (!row.matches.value_or(false)) {
            row.note = seen.tvSource.expired(now) ? "stale" : tvIssue(tv);
            row.note += ", wait only";
        }
        rows.push_back(std::move(row));
    }
    switches("after_route", goals.switches.afterRoute);
    const bool current = compared.audio_current;
    auto audio = target.audio;
    if (target.codecRule) {
        const auto& rule = *target.codecRule;
        const auto choice = codecChoice(rule, compared.branch, seen.codec.at(now));
        const auto note =
            choice.matches ? choice.describe(rule) : "wait for fresh codec, then " + choice.describe(rule);
        rows.push_back({"after_route", "signal.codec", rule.equals,
                        choice.observed.empty() ? "unknown" : choice.observed, choice.matches, note});
        if (choice.level)
            insertCompression(audio, *choice.level);
    }
    for (const auto& setting : audio) {
        const auto& value = setting.value;
        const bool compression = std::holds_alternative<denon::Compression>(value);
        const auto match = current ? denon::matches(receiver, value) : std::nullopt;
        GoalPreview row{"audio",
                        compression ? "receiver.compression" : setting.label,
                        audioValue(value),
                        match ? audioReading(value, receiver) : "unknown",
                        match,
                        {}};
        if (!current)
            row.note = "read after routing";
        else if (!match)
            row.note = "unavailable on this signal";
        rows.push_back(std::move(row));
    }
    return rows;
}
} // namespace sim
