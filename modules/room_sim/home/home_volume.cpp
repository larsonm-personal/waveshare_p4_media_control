#include "home_volume.h"

namespace sim {
void HomeVolume::turn(int steps, bool waking, av::Millis now, const puck::OutputLog& log) {
    if (waking && dial.wakeTurn(steps, now)) {
        log.line(now, "Checking Denon volume after wake");
    } else if (!dial.turn(steps, now) && dial.confirmed() && !dial.pending()) {
        log.volume(now, dial.confirmed()->db, dial.confirmed()->db);
    }
}

void HomeVolume::toggleMute(av::Millis now) {
    if (dial.target())
        dial.setMuted(!dial.target()->muted, now);
}

std::optional<volume::Command> HomeVolume::update(const denon::Zone* zone, bool levelAvailable,
                                                  puck::Screen screen, av::Millis now,
                                                  const puck::OutputLog& log) {
    if (!zone || zone->input.empty()) {
        if (!input.empty()) {
            input.clear();
            dial.reset(now);
        }
        return {};
    }
    const bool recovering = input == zone->input && !dial.confirmed();
    if (input != zone->input) {
        // Never carry unsent turns across a route change.
        input = zone->input;
        dial = volume::Dial({range.minDb, range.maxDb});
    }
    if (screen != puck::Screen::awake && !pending())
        return {};

    const bool waiting = dial.waiting();
    const bool checking = dial.refreshing();
    if (levelAvailable && zone->volumeDb && zone->muted)
        dial.observe({*zone->volumeDb, *zone->muted}, now, now);
    // Capture readback before next() can put another command in flight.
    const bool reported = recovering || (waiting && !dial.waiting());
    const auto command = dial.next(now);
    const auto& level = dial.confirmed();
    if ((waiting || checking) && !level && !dial.refreshing()) {
        log.line(now, "Denon level timed out after " + std::to_string(volume::Dial::timeoutMs) +
                          " ms. Cleared pending turns. Refreshing without retry.");
    } else if (level && reported) {
        log.line(now,
                 "Denon reported " + puck::dbText(level->db) + " dB, mute " + (level->muted ? "on" : "off"));
    }
    return command;
}

void HomeVolume::show(puck::Face& face) const {
    const auto& level = dial.confirmed();
    face.muted = false;
    if (!face.controls.volume || !level) {
        if (face.controls.volume && face.notice.empty())
            face.notice = "Checking volume";
        face.controls.volume = false;
        face.volume = "--";
        face.units.clear();
        face.level = 0;
        return;
    }
    face.showDb(level->db, range.maxDb, range.minDb);
    face.muted = level->muted;
    if (!face.notice.empty())
        return;
    if (dial.pending()) {
        const auto& target = *dial.target();
        if (target.muted != level->muted)
            face.notice = target.muted ? "Muting" : "Unmuting";
        else
            face.notice = "Target  " + puck::dbText(target.db) + " dB";
    } else if (!level->muted) {
        if (level->db == range.maxDb)
            face.notice = "Maximum volume";
        if (level->db == range.minDb)
            face.notice = "Minimum volume";
    }
}
} // namespace sim
