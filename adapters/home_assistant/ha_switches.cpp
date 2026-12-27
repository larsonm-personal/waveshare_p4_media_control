#include "ha_switches.h"
#include <iterator>
#include <algorithm>

namespace ha {
using av::Power;

Switches::Switches(const std::vector<std::string>& entities, const av::Policy& policy)
    : timeout(policy.timeout) {
    slots.reserve(entities.size());
    std::transform(entities.begin(), entities.end(), std::back_inserter(slots),
                   [](const auto& id) { return Slot{id}; });
    for (const auto& target : policy.guard)
        slots.at(target.slot).guarded = true;
}

void Switches::startScene() {
    // Drain an outstanding GET, but don't use it to satisfy the new goal.
    if (pending)
        pending->discard = true;
    for (auto& slot : slots) {
        slot.reading = {};
        slot.attempted = 0;
    }
}

void Switches::sample(av::State& seen) const {
    seen.switches.resize(slots.size());
    for (std::size_t i = 0; i < slots.size(); ++i)
        seen.switches[i] = slots[i].reading;
}

std::optional<SwitchAction> Switches::beginWrite(const av::Decision& step, Millis now) {
    const auto& cmd = step.command;
    if (sessionStopped || writing.device != av::Device::none || step.phase != av::Phase::send ||
        cmd.device != av::Device::outlet || cmd.power == Power::unknown || cmd.slot >= slots.size())
        return {};
    auto& slot = slots[cmd.slot];
    const auto seen = slot.reading.at(now);
    if (slot.id.empty() || slot.disabled || seen == Power::unknown || seen == cmd.power)
        return {};

    writing = cmd;
    sentAt = now;
    acknowledgement = Outcome::pending;
    slot.reading = {};
    slot.attempted = 0;
    if (pending && pending->slot == cmd.slot)
        pending->discard = true;
    return SwitchAction{slot.id, cmd.power == Power::on};
}

void Switches::stop() {
    sessionStopped = true;
    for (auto& slot : slots)
        slot.reading = {};
}

bool Switches::handlePermanentError(std::size_t index, Outcome outcome) {
    if (outcome == Outcome::stopSession) {
        stop();
    } else if (outcome == Outcome::stopEntity) {
        slots[index].disabled = true;
        slots[index].reading = {};
    } else
        return false;
    return true;
}

void Switches::recordWrite(Outcome result) {
    if (writing.device == av::Device::none)
        return;
    // A lost reply can mean the switch changed. Treat it like an accepted
    // request for scheduling purposes and wait for a new observation.
    acknowledgement = result;
    handlePermanentError(writing.slot, result);
}

std::optional<std::string> Switches::nextRead(const av::Decision& step, Millis now) {
    if (pending || sessionStopped)
        return {};
    const bool confirming = writing.device == av::Device::outlet;
    if (confirming && (acknowledgement == Outcome::pending || now <= sentAt))
        return {};
    if (step.command.device == av::Device::outlet) {
        const auto index = step.command.slot;
        auto& slot = slots.at(index);
        if (slot.id.empty() || slot.disabled)
            return {};
        if (step.phase == av::Phase::confirming || step.phase == av::Phase::finishing) {
            if (!confirming || writing.slot != index || !step.remaining)
                return {};
        } else if (step.phase != av::Phase::missing)
            return {};
        // Repeated ticks of the same wait never spend a second read.
        if (slot.attempted == step.attempt)
            return {};
        slot.attempted = step.attempt;
        pending = Pending{index, now};
        return slot.id;
    }
    if (step.phase == av::Phase::lead) {
        // Long leads need continuity. Renew halfway through a sample's
        // lifetime only if it would expire before the final recheck.
        for (std::size_t i = 0; i < slots.size(); ++i) {
            const auto& slot = slots[i];
            if (slot.guarded && slot.reading.at(now) == Power::off &&
                slot.reading.expired(now + step.remaining) && slot.reading.expired(now + av::maxAge / 2)) {
                pending = Pending{i, now};
                return slot.id;
            }
        }
    }
    return {};
}

std::optional<std::string> Switches::refresh(Millis now) {
    if (pending || sessionStopped)
        return {};
    // A disconnect can clear the goal after the server has accepted a write.
    // Confirm it on rejoin without sending it again.
    if (writing.device != av::Device::none && (acknowledgement == Outcome::pending || now <= sentAt))
        return {};
    for (std::size_t i = 0; i < slots.size(); ++i) {
        auto& slot = slots[i];
        if (slot.disabled || slot.id.empty() || slot.attempted)
            continue;
        if (slot.reading.at(now) != Power::unknown && !slot.reading.expired(now + av::maxAge / 2))
            continue;
        slot.attempted = 1;
        pending = Pending{i, now};
        return slot.id;
    }
    return {};
}

bool Switches::recordRead(const Reply& reply, Millis now) {
    if (!pending)
        return false;
    const auto read = *pending;
    pending.reset();
    if (sessionStopped || handlePermanentError(read.slot, reply.outcome) || read.discard)
        return false;
    auto& slot = slots[read.slot];
    Power value = Power::unknown;
    if (reply.outcome == Outcome::ok && now - read.started <= timeout) {
        if (reply.value.state == "on")
            value = Power::on;
        if (reply.value.state == "off")
            value = Power::off;
    }
    if (slot.reading.record(value, read.started, now) && value != Power::unknown) {
        if (writing.device == av::Device::outlet && writing.slot == read.slot)
            writing = {};
        slot.attempted = 0;
        return true;
    }
    return false;
}
} // namespace ha
