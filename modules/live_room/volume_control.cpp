#include "volume_control.h"
#include <nlohmann/json.hpp>
#include <utility>

namespace live_room {
using Json = nlohmann::json;
namespace {
const char* message(uint32_t reason) {
    switch (reason) {
    case PK_REASON_LIMIT_MISSING:
        return "Set volume_ceiling_db in room.jsonc to enable Denon volume and mute.";
    case PK_REASON_UNAVAILABLE:
        return "Check Denon input, volume and mute. No command sent.";
    case PK_REASON_LIMIT:
        return "Denon volume limit. No command sent.";
    case PK_REASON_BLOCKED:
        return "Denon changed or unavailable. No command sent.";
    case PK_REASON_UNCERTAIN:
        return "Denon reply lost. Check the current level. No write retry.";
    case PK_REASON_SOURCE:
        return "Denon input changed or readback unavailable. Cleared pending turns.";
    case PK_REASON_EXPIRED:
        return "Denon confirmation timed out. Cleared pending turns.";
    case PK_REASON_UNCHANGED:
        return "Denon level unchanged. No write retry.";
    case PK_REASON_EXTERNAL:
        return "Denon level changed elsewhere. Cleared pending turns.";
    default:
        return "Wait for the receiver.";
    }
}
} // namespace

void VolumeControl::reset(puck::Millis now) {
    PkBatch batch{};
    batch.kind = PK_EVENT_RESET;
    batch.now_ms = now;
    session.step(batch);
    current = {};
}

void VolumeControl::handle(const Json& data, Json& result, const denon::Reading* reading,
                           std::optional<double> ceiling, puck::Millis now, const puck::OutputLog& log) {
    const auto* zone = reading ? &reading->zone : nullptr;
    const auto* exact = std::exchange(evidence, nullptr);
    const bool completion = data.contains("level_result");
    PkBatch batch{};
    if (completion) {
        if (!current.operation || (exact && current.operation != exact->operation))
            return;
        if (exact) {
            // The receiver task advances the source generation on every
            // sameSignalSource failure, even if A -> B -> A is coalesced.
            batch =
                puck::abi::level(exact->sample, ceiling, now, exact->started, exact->received, exact->source);
        } else {
            const bool same = zone && denon::sameSignalSource(before, *zone);
            batch = puck::abi::level(zone, ceiling, now, now, now,
                                     same ? current.source : (current.source == 1 ? 2 : 1));
        }
        batch.operation = current.operation;
        batch.receipt_ms = exact ? exact->receipt : now;
        const auto& status = data.at("level_result");
        batch.kind = status == "sent"        ? PK_EVENT_SENT
                     : status == "blocked"   ? PK_EVENT_BLOCKED
                     : status == "uncertain" ? PK_EVENT_UNCERTAIN
                                             : PK_EVENT_READ;
    } else if (due(now)) {
        batch.now_ms = now;
        batch.kind = PK_EVENT_TICK;
    } else {
        if (!result.contains("action"))
            return;
        const auto& action = result.at("action");
        const auto& key = action.at("key");
        if (action.at("device") != "denon" || (key != "turn" && key != "mute"))
            return;
        batch = puck::abi::level(zone, ceiling, now, sample.value_or(now), receipt.value_or(now), source);
        batch.kind = key == "turn" ? PK_EVENT_TURN : PK_EVENT_TOGGLE;
        if (key == "turn")
            batch.steps = action.at("steps").get<int>();
        result.erase("action");
    }
    const auto reply = session.step(batch);
    if (batch.kind == PK_EVENT_SENT) {
        if (before.volumeDb != targetDb)
            log.volume(now, *before.volumeDb, targetDb, "HTTP");
        else
            log.mute(now, targetMute, "HTTP");
    }
    if (reply.reason != PK_REASON_BUSY)
        current = reply.effect == PK_EFFECT_REVOKE ? PkTicket{} : reply.ticket;
    if (reply.reason == PK_REASON_CONFIRMED) {
        log.line(now,
                 "Denon confirmed " + puck::dbText(targetDb) + " dB, mute " + (targetMute ? "on" : "off"));
    } else if (reply.reason != PK_REASON_NONE) {
        log.line(now, message(reply.reason));
        result["stop_turns"] = true;
    } else if (reply.effect == PK_EFFECT_READ) {
        log.line(now, "Denon readback retry " + std::to_string(reply.attempt) + "/2. No write retry.");
        result["action"] = {{"device", "denon"}, {"key", "level_read"}};
    } else if (const auto command = puck::abi::command(reply.effect, reply.value)) {
        before = *zone;
        targetDb = *zone->volumeDb;
        targetMute = *zone->muted;
        auto& action = result["action"];
        action = {{"device", "denon"}, {"ceiling_db", *ceiling}};
        if (const auto* level = std::get_if<denon::SetVolume>(&*command)) {
            action["key"] = "volume";
            action["db"] = targetDb = level->db;
        } else {
            action["key"] = "mute";
            action["muted"] = targetMute = std::get<denon::SetMute>(*command).muted;
        }
    }
}
} // namespace live_room
