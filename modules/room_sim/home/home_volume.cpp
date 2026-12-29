#include "home_volume.h"

namespace sim {
using puck::abi::adjust;
void HomeVolume::select() {
    dial = adjust(*controller, PK_ENCODER_SELECT, 0, 0, {}, range.minDb, range.maxDb);
}

void HomeVolume::turn(int steps, bool waking, av::Millis now, const puck::OutputLog& log) {
    if (waking) {
        dial = adjust(*controller, PK_ENCODER_WAKE, now, steps);
        if (dial.accepted) {
            log.line(now, "Checking Denon volume after wake");
            return;
        }
    }
    dial = adjust(*controller, PK_ENCODER_TURN, now, steps);
    if (!dial.accepted && dial.seen && !dial.pending)
        log.volume(now, dial.seen->db, dial.seen->db);
}

void HomeVolume::toggleMute(av::Millis now) {
    dial = adjust(*controller, PK_ENCODER_TOGGLE, now);
}

std::optional<denon::Command> HomeVolume::update(const denon::Zone* zone, bool levelAvailable,
                                                 puck::Screen screen, av::Millis now,
                                                 const puck::OutputLog& log) {
    if (!zone || zone->input.empty()) {
        if (!input.empty()) {
            input.clear();
            dial = adjust(*controller, PK_ENCODER_CLEAR, now);
        }
        return {};
    }
    const bool recovering = input == zone->input && !dial.seen;
    if (input != zone->input) {
        // Never carry unsent turns across a route change.
        input = zone->input;
        select();
    }
    if (screen != puck::Screen::awake && !pending())
        return {};

    const bool waiting = dial.waiting;
    const bool checking = dial.wake;
    std::optional<puck::abi::DemoSample> sample;
    if (levelAvailable && zone->volumeDb && zone->muted)
        sample = puck::abi::DemoSample{*zone->volumeDb, *zone->muted};
    dial = adjust(*controller, PK_ENCODER_POLL, now, 0, sample);
    const bool reported = recovering || (waiting && (!dial.waiting || dial.change));
    const auto& level = dial.seen;
    if ((waiting || checking) && !level && !dial.wake) {
        log.line(now, "Denon level timed out after " + std::to_string(PK_ENCODER_TIME_TIMEOUT) +
                          " ms. Cleared pending turns. Refreshing without retry.");
    } else if (level && reported) {
        log.line(now,
                 "Denon reported " + puck::dbText(level->db) + " dB, mute " + (level->muted ? "on" : "off"));
    }
    return dial.change;
}

void HomeVolume::show(puck::Face& face) const {
    const auto& level = dial.seen;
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
    if (dial.pending) {
        const auto& target = *dial.target;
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
