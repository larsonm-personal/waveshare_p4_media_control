#include "volume.h"
#include <algorithm>
#include <cmath>

namespace volume {
namespace {
bool halfStep(double db) {
    return std::isfinite(db) && std::fmod(db, 0.5) == 0;
}

bool same(Level a, Level b) {
    return a.db == b.db && a.muted == b.muted;
}
} // namespace

Dial::Dial(Limits bounds) : limits(bounds) {
    if (!halfStep(bounds.floorDb) || !bounds.ceilingDb || !halfStep(*bounds.ceilingDb) ||
        bounds.floorDb >= *bounds.ceilingDb || !halfStep(bounds.stepDb) || bounds.stepDb <= 0 ||
        bounds.stepDb > maxChangeDb)
        limits.ceilingDb.reset();
}

bool Dial::pending() const {
    return refreshing() || waiting() || (seen && desired && !same(*seen, *desired));
}

void Dial::reset(Millis now) {
    ignoreThrough = now;
    wake.reset();
    seen.reset();
    sent.reset();
    desired.reset();
}

bool Dial::fresh(Millis now) {
    if (!seen)
        return false;
    if (now < seenAt || now - seenAt >= staleMs || (sent && (now < sentAt || now - sentAt >= timeoutMs))) {
        reset(now);
        return false;
    }
    return true;
}

void Dial::observe(Level level, Millis sampledAt, Millis now) {
    // Record when the read started. A late response to an earlier read
    // cannot acknowledge a newer command or repopulate a reset session.
    if (sampledAt > now || now - sampledAt >= staleMs || (ignoreThrough && sampledAt <= *ignoreThrough) ||
        (seen && sampledAt < seenAt))
        return;
    if (!halfStep(level.db) || level.db < limits.floorDb) {
        reset(now);
        return;
    }

    // An idle dial can take a fresh sample immediately after a long gap.
    // A late reply to pending work must still expire that work first.
    if (seen && pending() && !fresh(now))
        return;
    if (sent && sampledAt <= sentAt)
        return;
    if (sent && same(level, *sent)) {
        sent.reset(); // Keep any subsequent turns made during the round trip.
    } else if (!seen || !same(level, *seen)) {
        // An external remote changed the level or mute. Follow it, discarding
        // local intentions. Never try to fight it with a correction.
        sent.reset();
        desired = level;
    }
    seen = level;
    seenAt = sampledAt;
    if (wake) {
        const auto held = *wake;
        wake.reset();
        if (now - held.started < timeoutMs)
            adjust(held.deltaDb, held.started);
    }
}

bool Dial::wakeTurn(int steps, Millis now) {
    if (!steps || !enabled() || !seen || sent || !same(*seen, *desired))
        return false;
    reset(now); // Ignore every read started before or at wake.
    wake = Wake{now, 0};
    return turn(steps, now);
}

bool Dial::turn(int steps, Millis now) {
    const double delta = steps * limits.stepDb;
    if (wake) {
        const double requested = std::clamp(wake->deltaDb + delta, -maxChangeDb, maxChangeDb);
        if (now - wake->started >= timeoutMs || requested == wake->deltaDb)
            return false;
        wake->deltaDb = requested;
        return true;
    }
    return fresh(now) && enabled() && steps && adjust(delta, now);
}

bool Dial::adjust(double deltaDb, Millis started) {
    if (seen->db > *limits.ceilingDb)
        return false;
    const double base = sent ? sent->db : seen->db;
    const double low = std::max(limits.floorDb, base - maxChangeDb);
    const double high = std::min(*limits.ceilingDb, base + maxChangeDb);
    const double nextDb = std::clamp(desired->db + deltaDb, low, high);
    if (nextDb == desired->db)
        return false;
    if (desired->db == base)
        batchStart = started;
    desired->db = nextDb;
    return true;
}

bool Dial::setMuted(bool muted, Millis now) {
    if (!fresh(now) || !enabled() || desired->muted == muted)
        return false;
    if (!muted && seen->db > *limits.ceilingDb)
        return false;
    desired->muted = muted;
    return true;
}

std::optional<Command> Dial::next(Millis now, Batch batch) {
    if (wake && now - wake->started >= timeoutMs)
        reset(now);
    if (!fresh(now) || !enabled() || sent || same(*desired, *seen))
        return {};
    // Mute immediately. When unmuting after a level change, first wait
    // until the intended level is actually reported by the receiver.
    Level expected = *seen;
    const bool muteFirst = desired->muted && !seen->muted;
    if (!muteFirst && desired->db != seen->db) {
        if (now < batchStart || (batch == Batch::collecting && now - batchStart < batchMs))
            return {};
        expected.db = desired->db;
    } else {
        expected.muted = desired->muted;
    }
    sent = expected;
    sentAt = now;
    if (expected.db != seen->db)
        return SetVolume{expected.db};
    return SetMute{expected.muted};
}
} // namespace volume
