#include "sequence.h"
#include <algorithm>
#include <utility>

namespace av {
namespace {
using P = Power;
Decision missing(Device device) { return {Phase::missing, {device}}; }
Decision send(Device device, P power) { return {Phase::send, {device, power}}; }
bool needsChange(Goal goal, P value) {
    return (goal == Goal::on && value != P::on) || (goal == Goal::off && value != P::off);
}

// All routes to a receiver power change share this check. The later
// uninterrupted off interval determines when standby becomes eligible.
Decision quiet(const State& s, Millis now, Millis lead) {
    const P a = s.subA.at(now), b = s.subB.at(now);
    if (a == P::on) return send(Device::subA, P::off);
    if (b == P::on) return send(Device::subB, P::off);
    if (a != P::off) return missing(Device::subA);
    if (b != P::off) return missing(Device::subB);
    const Millis since = std::max(s.subA.since(), s.subB.since());
    const Millis elapsed = now - since;
    if (elapsed < lead) return {Phase::lead, {}, lead - elapsed};
    // A pair of cached replies from before the deadline is insufficient.
    if (lead && s.subA.predates(since + lead)) return missing(Device::subA);
    if (lead && s.subB.predates(since + lead)) return missing(Device::subB);
    return {Phase::ready};
}
} // namespace

Decision plan(const Target& t, const State& s, Millis now, Timing policy) {
    const P avr = s.receiver.at(now), tv = s.tv.at(now);
    const bool changeTv = needsChange(t.tv, tv);
    const bool changeAvr = needsChange(t.receiver, avr);
    const bool linked = changeTv && policy.linkedTv;
    // During a source change, loss of feedback alone must not cut power
    // to a running pair. Wait until we know a power change is required.
    if (t.sound && avr == P::unknown) return missing(Device::receiver);
    if (t.sound && linked && tv == P::unknown) return missing(Device::tv);
    if (!t.sound || changeAvr || linked || avr != P::on) {
        const bool mayStop = (changeAvr || linked) && avr != P::off;
        const auto guard = quiet(s, now, mayStop ? policy.offLead : 0);
        if (guard.phase != Phase::ready) return guard;
    }
    if (avr == P::unknown && (changeAvr || linked || !t.input.empty()))
        return missing(Device::receiver);
    // During full shutdown confirm receiver standby before switching the TV.
    if (changeAvr && t.receiver == Goal::off) return send(Device::receiver, P::off);
    if (changeAvr && !linked) return send(Device::receiver, P::on);
    if (changeTv) {
        if (tv == P::unknown) return missing(Device::tv);
        return send(Device::tv, t.tv == Goal::on ? P::on : P::off);
    }
    if (policy.linkedTv && t.tv != Goal::leave && s.receiver.predates(s.tv.since()))
        return missing(Device::receiver);
    if ((t.sound || !t.input.empty()) && avr != P::on) return missing(Device::receiver);
    if (!t.input.empty()) {
        auto input = s.input.at(now);
        if (input.empty() || s.input.predates(s.receiver.since()))
            return missing(Device::input);
        if (input != t.input) return {Phase::send, {Device::input, P::unknown, t.input}};
    }
    if (!t.sound) return {Phase::ready};
    const P a = s.subA.at(now), b = s.subB.at(now);
    if (a == P::on && b == P::on) return {Phase::ready};
    if (a == P::unknown) return missing(Device::subA);
    if (b == P::unknown) return missing(Device::subB);
    const Millis onSince = policy.linkedTv ? std::max(s.receiver.since(), s.tv.since()) : s.receiver.since();
    const Millis elapsed = now - onSince;
    if (elapsed < policy.onDelay) return {Phase::settling, {}, policy.onDelay - elapsed};
    if (s.receiver.predates(onSince + policy.onDelay)) return missing(Device::receiver);
    if (!t.input.empty() && s.input.predates(onSince + policy.onDelay)) return missing(Device::input);
    return send(a == P::off ? Device::subA : Device::subB, P::on);
}

void Sequence::start(Target target, Millis now, std::size_t settings) {
    desired = std::move(target);
    current = {Phase::ready};
    // Keep a hard stop even when different readings keep changing. Allow a
    // retry budget for the receiver, TV, input and each requested setting.
    // The two plugs can need both an initial off and a later on.
    const Millis steps = 3 + (desired->sound ? 4 : 2) + settings;
    stopAt = now + timing.onDelay + timing.offLead + steps * timing.maxAttempts * timing.timeout;
}

Decision Sequence::poll(const State& seen, Millis now, std::string_view audio) {
    if (!desired) return current;

    // Recompute before considering a retry. Feedback at the deadline wins.
    auto next = plan(*desired, seen, now, timing);
    // Power, routing and the plug interlocks take priority. A receiver
    // adapter supplies the setting value and decides what is supported.
    if (next.phase == Phase::ready && desired->receiver == Goal::on && !audio.empty())
        next = {Phase::send, {Device::audio, Power::unknown, {}, std::string(audio)}};
    const bool waiting = next.command.device != Device::none;
    const bool same = waiting && next.command.device == current.command.device &&
                      next.command.setting == current.command.setting;
    const bool timeout = same && now >= retryAt;
    if (next.phase == Phase::ready) {
        desired.reset();
    } else if (timeout && current.attempt >= timing.maxAttempts) {
        desired.reset();
        next.phase = Phase::failed;
        next.attempt = current.attempt;
    } else if (now >= stopAt) {
        desired.reset();
        next = {Phase::failed}; // The whole scene expired.
    } else if (waiting) {
        next.attempt = same ? current.attempt : 1;
        if (timeout) ++next.attempt;
        if (!same || timeout) sent = false;

        if (next.phase == Phase::send && sent) next.phase = Phase::confirming;
        if (next.phase == Phase::send) sent = true;
        // Give a command a full timeout even if the first reading was missing.
        if (!same || timeout || next.phase == Phase::send) retryAt = now + timing.timeout;
    }
    current = next;
    return current;
}
} // namespace av
