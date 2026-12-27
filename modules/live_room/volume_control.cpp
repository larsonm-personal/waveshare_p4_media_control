#include "volume_control.h"
#include <nlohmann/json.hpp>

namespace live_room {
using Json = nlohmann::json;

void VolumeControl::handle(const Json& data, Json& result, const denon::Reading* reading,
                           std::optional<double> ceiling, puck::Millis now, const puck::OutputLog& log) {
    const auto* zone = reading ? &reading->zone : nullptr;
    const bool active = zone && denon::canReadSignal(*zone) && zone->volumeDb && zone->muted;
    auto stop = [&](const std::string& reason) {
        log.line(now, reason);
        result["stop_turns"] = true;
        dial.reset();
    };

    if (!data.contains("level_result")) {
        if (!result.contains("action"))
            return;
        auto& action = result.at("action");
        const auto& key = action.at("key");
        if (action.at("device") != "denon" || (key != "turn" && key != "mute"))
            return;
        if (!ceiling) {
            result.erase("action");
            return stop("Set volume_ceiling_db in room.jsonc to enable Denon volume and mute.");
        }
        if (!active) {
            result.erase("action");
            return stop("Check Denon input, volume and mute. No command sent.");
        }
        before = *zone;
        retries = 0;
        dial.emplace(volume::Limits{-80, ceiling});
        dial->observe({*zone->volumeDb, *zone->muted}, now, now);
        if (key == "turn")
            dial->turn(action.at("steps").get<int>(), now);
        else
            dial->setMuted(!*zone->muted, now);
        const auto command = dial->next(now, volume::Batch::complete);
        if (!command) {
            result.erase("action");
            return stop("Denon volume limit. No command sent.");
        }
        action = {{"device", "denon"}, {"ceiling_db", *ceiling}};
        if (const auto* level = std::get_if<volume::SetVolume>(&*command)) {
            action["key"] = "volume";
            action["db"] = level->db;
        } else {
            action["key"] = "mute";
            action["muted"] = std::get<volume::SetMute>(*command).muted;
        }
        return;
    }

    if (!dial)
        return;
    const auto& delivery = data.at("level_result");
    const auto target = *dial->target();
    if (delivery == "sent") {
        if (target.db != before.volumeDb)
            log.volume(now, *before.volumeDb, target.db, "HTTP");
        else
            log.mute(now, target.muted, "HTTP");
    }
    if (delivery == "blocked")
        return stop("Denon changed or unavailable. No command sent.");
    if (delivery == "uncertain")
        return stop("Denon reply lost. Check the current level. No write retry.");
    if (!active || !denon::sameSignalSource(before, *zone))
        return stop("Denon input changed or readback unavailable. Cleared pending turns.");
    dial->observe({*zone->volumeDb, *zone->muted}, now, now);
    if (!dial->confirmed())
        return stop("Denon confirmation timed out. Cleared pending turns.");
    if (dial->waiting()) {
        if (retries == 2)
            return stop("Denon level unchanged. No write retry.");
        log.line(now, "Denon readback retry " + std::to_string(++retries) + "/2. No write retry.");
        result["action"] = {{"device", "denon"}, {"key", "level_read"}};
        return;
    }
    if (zone->volumeDb != target.db || zone->muted != target.muted)
        return stop("Denon level changed elsewhere. Cleared pending turns.");
    log.line(now,
             "Denon confirmed " + puck::dbText(target.db) + " dB, mute " + (target.muted ? "on" : "off"));
    dial.reset();
}
} // namespace live_room
