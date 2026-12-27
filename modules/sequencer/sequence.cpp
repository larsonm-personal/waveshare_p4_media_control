#include "sequence.h"
#include <algorithm>
#include <utility>

namespace av {
namespace {
using P = Power;
using switch_plan::Targets;
Decision missing(Device device) {
    return {Phase::missing, {device}};
}
bool needsChange(Goal goal, P value) {
    return (goal == Goal::on && value != P::on) || (goal == Goal::off && value != P::off);
}

bool unresolved(const Command& cmd, const State& s, Millis now, std::string_view audio) {
    if (cmd.device == Device::input)
        return !cmd.input.empty() && (s.receiver.at(now) != P::on || s.input.at(now) != cmd.input);
    // A gap in the route prevents the audio check. No new setting means
    // no evidence that the previous write succeeded.
    if (cmd.device == Device::audio)
        return audio.empty() || cmd.setting == audio;
    if (cmd.power == P::unknown)
        return false;
    if (cmd.device == Device::receiver)
        return s.receiver.at(now) != cmd.power;
    if (cmd.device == Device::tv)
        return s.tv.at(now) != cmd.power;
    return false;
}

Command outlet(const switch_plan::Target& task) {
    return {Device::outlet, task.on ? P::on : P::off, {}, {}, task.slot, task.required, task.group};
}

// Entry requests run once. After-route requests can also have a receiver-on delay.
Decision switches(const Targets& tasks, const State& s, Millis now, Millis onSince = 0,
                  bool checkInput = false) {
    for (const auto& task : tasks) {
        const auto& reading = s.outlet(task.slot);
        const auto state = reading.at(now);
        const auto cmd = outlet(task);
        if (state == cmd.power)
            continue;
        if (state == P::unknown)
            return {Phase::missing, cmd};
        if (task.receiverOnMs) {
            const auto due = onSince + task.receiverOnMs;
            if (now < due)
                return {Phase::settling, cmd, due - now};
            if (s.receiver.at(now) != P::on || s.receiver.predates(due))
                return missing(Device::receiver);
            if (checkInput && s.input.predates(due))
                return missing(Device::input);
        }
        return {Phase::send, cmd};
    }
    return {Phase::ready};
}

// The guard is independent of the scene's entry list. Check it again on
// every possible power change, including a linked TV request or retry.
Decision guardedPower(const Policy& policy, const State& s, Millis now, const Command& power, bool mayStop) {
    Millis since = 0;
    for (const auto& task : policy.guard) {
        const auto& reading = s.outlet(task.slot);
        const auto state = reading.at(now);
        if (state != P::off)
            return {state == P::on ? Phase::send : Phase::missing,
                    {Device::outlet, P::off, {}, {}, task.slot, true, task.group}};
        since = std::max(since, reading.since());
    }
    if (mayStop && !policy.guard.empty() && policy.offLead) {
        const auto due = since + policy.offLead;
        if (now < due)
            return {Phase::lead, power, due - now};
        const auto stale = std::find_if(policy.guard.begin(), policy.guard.end(),
                                        [&](const auto& task) { return s.outlet(task.slot).predates(due); });
        if (stale != policy.guard.end())
            return {Phase::missing, {Device::outlet, P::off, {}, {}, stale->slot, true, stale->group}};
    }
    return {Phase::send, power};
}

Decision route(const Target& t, const State& s, Millis now, const Policy& policy) {
    const bool checkTv = policy.linkedTv && t.tv != Goal::leave;
    const P avr = checkTv && s.receiver.predates(s.tv.since()) ? P::unknown : s.receiver.at(now);
    const P tv = s.tv.at(now);
    const bool changeTv = needsChange(t.tv, tv);
    const bool changeAvr = needsChange(t.receiver, avr);
    const bool linked = changeTv && checkTv;
    // A missing reading alone must never cycle a running system.
    if (avr == P::unknown && (changeAvr || linked || !t.input.empty()))
        return missing(Device::receiver);
    if (linked && tv == P::unknown)
        return missing(Device::tv);

    // Shut the receiver down first. For a linked startup the TV might wake it.
    const bool receiverFirst = changeAvr && (t.receiver == Goal::off || !linked);
    if (receiverFirst || changeTv) {
        if (!receiverFirst && tv == P::unknown)
            return missing(Device::tv);
        const auto firstGoal = receiverFirst ? t.receiver : t.tv;
        const Command cmd{receiverFirst ? Device::receiver : Device::tv,
                          firstGoal == Goal::on ? P::on : P::off};
        if (receiverFirst || linked)
            return guardedPower(policy, s, now, cmd, avr != P::off);
        return {Phase::send, cmd};
    }

    // Even if the receiver is already off, a protected switch that came
    // back on during the transition still needs a confirmed off state.
    if (t.receiver == Goal::off) {
        auto quiet = switches(policy.guard, s, now);
        if (quiet.phase != Phase::ready)
            return quiet;
    }
    const Millis onSince = checkTv ? std::max(s.receiver.since(), s.tv.since()) : s.receiver.since();
    if (!t.input.empty()) {
        if (avr != P::on)
            return missing(Device::receiver);
        const auto input = s.input.at(now);
        if (input.empty() || s.input.predates(onSince))
            return missing(Device::input);
        if (input != t.input)
            return {Phase::send, {Device::input, P::unknown, t.input}};
    }
    // Let HDMI-CEC settle before after-route tasks or audio. Both an
    // unknown source and a different port consume the same read budget.
    if (!t.tvInput.empty() && s.activeTvSource(now).input != t.tvInput)
        return missing(Device::tvInput);
    return switches(t.switches.afterRoute, s, now, onSince, !t.input.empty());
}

Millis duration(const Target& t, const Policy& p, std::size_t settings) {
    const bool receiver = t.receiver != Goal::leave;
    const bool tv = t.tv != Goal::leave;
    const auto& phases = t.switches;
    Millis steps = phases.before.size() + phases.afterRoute.size() + settings;
    if (receiver)
        ++steps;
    if (tv)
        ++steps;
    if (!t.input.empty())
        ++steps;
    if (!t.tvInput.empty())
        ++steps;
    Millis wait = 0;
    if ((receiver || (tv && p.linkedTv)) && !p.guard.empty()) {
        if (t.receiver == Goal::off || (tv && p.linkedTv))
            wait = p.offLead;
        // A required off request in 'before' already covers this slot.
        steps += std::count_if(p.guard.begin(), p.guard.end(), [&](const auto& guard) {
            return std::none_of(phases.before.begin(), phases.before.end(), [&](const auto& task) {
                return task.slot == guard.slot && !task.on && task.required;
            });
        });
    }
    // All receiver-on waits start at the same confirmation.
    Millis settle = 0;
    for (const auto& task : phases.afterRoute)
        settle = std::max<Millis>(settle, task.receiverOnMs);
    return wait + settle + steps * p.maxAttempts * p.timeout;
}
} // namespace

Decision plan(const Target& t, const State& s, Millis now, const Policy& policy) {
    const auto before = switches(t.switches.before, s, now);
    return before.phase == Phase::ready ? route(t, s, now, policy) : before;
}

void Sequence::start(Target target, Millis now, std::size_t settings) {
    stopAt = now + duration(target, policy, settings);
    desired = std::move(target);
    current = {Phase::ready};
    equipment = {};
    outlets.clear();
    inheritedUntil = now + policy.timeout * policy.maxAttempts;
}

Sequence::Pending& Sequence::budget(const Command& cmd) {
    if (cmd.device != Device::outlet)
        return equipment;
    if (cmd.slot >= outlets.size())
        outlets.resize(cmd.slot + 1);
    return outlets[cmd.slot];
}

Decision Sequence::waitForWrite(const Command& command, Millis now) {
    // A replacement waits for the previous scene's accepted request. It
    // never spends a retry for the new goal or resends the old request.
    if (current.phase == Phase::ready)
        stopAt += policy.timeout * policy.maxAttempts;
    const bool inherited = current.phase == Phase::ready || current.phase == Phase::finishing;
    auto& active = budget(command);
    const auto end =
        inherited ? inheritedUntil : active.deadline + (policy.maxAttempts - active.attempt) * policy.timeout;
    // Each remaining interval allows a confirmation read, never a second write.
    // A shorter whole-scene deadline must not advance the read counter.
    const auto attempt = now >= end
                             ? policy.maxAttempts
                             : policy.maxAttempts - static_cast<unsigned>((end - now - 1) / policy.timeout);
    const auto deadline = std::min(end, stopAt);
    if (now >= deadline)
        return {Phase::failed, command, 0, attempt};
    if (!inherited && attempt > active.attempt) {
        // A late mismatch may still use this interval, but cannot reclaim the earlier ones.
        active.deadline += (attempt - active.attempt) * policy.timeout;
        active.attempt = attempt;
        active.sent = false;
    }
    return {inherited ? Phase::finishing : Phase::confirming, command, deadline - now, attempt};
}

Decision Sequence::exhausted(Pending& pending) {
    if (pending.command.required)
        return {Phase::failed, pending.command, 0, pending.attempt};

    // Only a completed or unsubmitted optional request can be skipped.
    // The warning consumes a poll. Leave the next target its full budget.
    auto& phases = desired->switches;
    auto& tasks = phases.before.empty() ? phases.afterRoute : phases.before;
    tasks.erase(std::remove_if(tasks.begin(), tasks.end(),
                               [&](const auto& task) { return task.slot == pending.command.slot; }),
                tasks.end());
    stopAt += policy.timeout;
    const Decision warning{Phase::skipped, pending.command, 0, pending.attempt};
    pending = {};
    return warning;
}

Decision Sequence::advance(const State& seen, Millis now, const AudioCheck& check) {
    // A later phase may deliberately reverse a 'before' target. Retire
    // the entry list once, without ever retiring the separate power guard.
    auto& entry = desired->switches.before;
    auto next = switches(entry, seen, now);
    if (next.phase == Phase::ready) {
        entry.clear();
        next = route(*desired, seen, now, policy);
    }
    std::string_view audio;
    if (next.phase == Phase::ready && desired->receiver == Goal::on) {
        const auto step = check();
        audio = step.setting;
        using Status = AudioStep::Status;
        if (step.status == Status::waiting || step.status == Status::failed) {
            // The caller owns this single observation window. It does not
            // consume a write attempt or turn a missing reading into a send.
            return {step.status == Status::waiting ? Phase::missing : Phase::failed,
                    {Device::audio, P::unknown, {}, std::string(audio)},
                    step.remaining};
        }
        if (step.status == Status::missing)
            next = missing(Device::audio);
        else if (!audio.empty())
            next = {Phase::send, {Device::audio, P::unknown, {}, std::string(audio)}};
    }
    if (next.phase == Phase::ready)
        return next;

    // Only a confirmed result releases a budget. In particular a cached
    // off value from before the guard deadline cannot reset a read retry.
    const auto& cmd = next.command;
    for (auto& item : outlets) {
        if (!item.attempt)
            continue;
        if (cmd.device == Device::outlet && cmd.slot == item.command.slot && next.phase == Phase::missing)
            continue;
        if (seen.outlet(item.command.slot).at(now) == item.command.power)
            item = {};
    }
    if (equipment.sent && !unresolved(equipment.command, seen, now, audio))
        equipment = {};
    if (next.phase != Phase::send && next.phase != Phase::missing)
        return next;

    auto& pending = budget(cmd);
    const bool same = cmd.device == pending.command.device && cmd.setting == pending.command.setting &&
                      (cmd.device != Device::outlet || cmd.power == pending.command.power);
    // Missing receiver power while checking a route must not restart the input budget.
    const bool keep = same || (next.phase == Phase::missing && unresolved(pending.command, seen, now, audio));
    if (!keep)
        pending = {cmd, 1, now + policy.timeout};
    else if (now >= pending.deadline) {
        if (pending.attempt >= policy.maxAttempts)
            return exhausted(pending);
        ++pending.attempt;
        pending.sent = false;
        pending.deadline = now + policy.timeout;
    }
    next.attempt = pending.attempt;
    if (next.phase == Phase::send && pending.sent)
        next.phase = Phase::confirming;
    // Do not retry against a cached mismatch from an earlier attempt.
    if (next.phase == Phase::send && pending.attempt > 1) {
        const auto attemptStart = pending.deadline - policy.timeout;
        if ((cmd.device == Device::outlet && seen.outlet(cmd.slot).predates(attemptStart)) ||
            ((cmd.device == Device::input || cmd.device == Device::audio) &&
             seen.input.predates(attemptStart)))
            next.phase = Phase::missing;
    }
    if (next.phase == Phase::send) {
        pending.command = cmd;
        pending.sent = true;
        pending.deadline = now + policy.timeout;
    }
    return next;
}

Decision Sequence::poll(const State& seen, Millis now, std::string_view audio, const Command& inFlight) {
    return pollWithAudio(seen, now, inFlight, [audio] { return AudioStep{audio}; });
}

Decision Sequence::pollWithAudio(const State& seen, Millis now, const Command& inFlight,
                                 const AudioCheck& check) {
    if (!desired)
        return current;
    const bool busy = inFlight.device != Device::none;
    current = busy ? waitForWrite(inFlight, now) : advance(seen, now, check);
    // Recompute before checking the whole-scene limit. A final matching
    // observation at the deadline wins, but no new write may be issued.
    if (current.phase != Phase::ready && current.phase != Phase::failed && now >= stopAt)
        current = {Phase::failed};
    if (current.phase == Phase::ready || current.phase == Phase::failed)
        desired.reset();
    return current;
}
} // namespace av
