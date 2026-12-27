#include "denon_step.h"
#include "denon_face.h"
#include <volume.h>
#include <utility>

namespace puck {
DenonStep::DenonStep(double startDb, puck::OutputLog log)
    : output(std::move(log)), start(startDb), target{startDb - 0.5},
      validStart(start < 0 && denon::commandPath(denon::SetVolume{start}) && denon::commandPath(target)) {
    if (!validStart) {
        stop("Invalid level");
        return;
    }
    output.line(0, "Denon step trial. One guarded HTTP write, no write retries.");
}

bool DenonStep::fresh(Millis now) const {
    return latest && now - sampled < volume::Dial::staleMs;
}

bool DenonStep::ready(Millis now) const {
    return fresh(now) && denon::canReadSignal(*latest) && latest->muted == false && latest->volumeDb == start;
}

void DenonStep::arm(Millis now) {
    if (phase != Phase::watching || !ready(now))
        return;
    phase = Phase::armed;
    output.line(now, "Armed one downward step");
    deadline = now + 10000;
}

void DenonStep::cancel() {
    if (phase == Phase::armed || phase == Phase::queued)
        phase = Phase::watching;
}

void DenonStep::turn(int steps, Millis now) {
    tick(now);
    if (steps > 0)
        cancel();
    if (phase != Phase::armed || steps >= 0)
        return;
    phase = Phase::queued;
    requestedAt = now;
    deadline = now + volume::Dial::staleMs;
}

void DenonStep::stop(const std::string& reason) {
    phase = Phase::stopped;
    message = reason;
}

// Include any poll already in flight when the user turned the dial. A later
// observation must not replace the elapsed time of the original decision.
void DenonStep::result(Millis now, const std::string& detail) {
    if (!duration.empty()) {
        // A guard may report that nothing was sent after the UI timed out.
        output.line(now, detail);
        return;
    }
    duration = std::to_string(now - requestedAt) + " ms";
    output.line(now, detail + " (" + duration + " from gesture)");
}

void DenonStep::tick(Millis now) {
    if (phase == Phase::armed || phase == Phase::queued) {
        if (!ready(now) || now >= deadline)
            cancel();
    } else if (phase == Phase::verifying && now >= deadline) {
        result(now, "Denon confirmation timed out. No write retry.");
        stop("Not confirmed");
    }
}

std::optional<DenonStep::Step> DenonStep::dispatch(Millis now) {
    tick(now);
    if (phase != Phase::queued)
        return {};
    phase = Phase::verifying;
    const auto input = denon::inputFromName(latest->input);
    output.line(now, std::string("Checking Denon ") + (input ? denon::name(*input) : "main zone") +
                         " before one step from " + dbText(start) + " to " + dbText(target.db) + " dB");
    return Step{*latest, target, deadline - now};
}

void DenonStep::finish(const Reply& reply, Millis started, Millis now) {
    if (reply.write == denon::SendResult::skipped)
        return skipped(now);
    if (reply.write == denon::SendResult::acknowledged)
        sent(now);
    if (reply.write == denon::SendResult::uncertain) {
        // A fresh observation can restore the level without attributing the
        // change to a request whose acknowledgement was lost.
        failed("Reply lost", now);
    }
    if (reply.zone)
        record(*reply.zone, started, now);
    else if (reply.write != denon::SendResult::uncertain)
        failed(reply.write ? "Readback failed" : "Receiver unavailable", now);
}

void DenonStep::sent(Millis now) const {
    output.volume(now, start, target.db, "HTTP");
}

void DenonStep::record(const denon::Zone& zone, Millis started, Millis now) {
    tick(now);
    if (now - started >= volume::Dial::staleMs) {
        failed("Reading expired", now);
        return;
    }
    const bool same = latest && denon::sameSignalSource(*latest, zone) && zone.muted == false;
    if ((phase == Phase::stopped || phase == Phase::confirmed) && denon::canReadSignal(zone) &&
        zone.volumeDb && (!latest || latest->volumeDb != zone.volumeDb))
        output.line(now, "Denon now reports " + dbText(*zone.volumeDb) + " dB. Controls locked.");
    latest = zone;
    sampled = started;
    nextRead = now + 1000;
    if (!same || !ready(now))
        cancel();
    if (phase == Phase::verifying) {
        if (same && zone.volumeDb == target.db) {
            phase = Phase::confirmed;
            result(now, "Denon confirmed " + dbText(target.db) + " dB");
        } else if (same && zone.volumeDb == start && ++checks < 3) {
            nextRead = now + 250;
            output.line(now, "Scheduled readback retry " + std::to_string(checks) +
                                 "/2 in 250 ms. No write retry.");
        } else {
            result(now, same ? "Denon level not confirmed. No write retry."
                             : "Denon source, mode or mute changed. No write retry.");
            stop("Not confirmed");
        }
    }
}

void DenonStep::skipped(Millis now) {
    result(now, "Denon guard rejected the change. No step sent.");
    latest.reset();
    nextRead = now;
    stop("No step sent");
}

void DenonStep::failed(const std::string& reason, Millis now) {
    latest.reset();
    nextRead = now + 5000;
    cancel();
    if (phase == Phase::verifying) {
        result(now, "Denon request failed. No write retry. " + reason + ".");
        stop("Not confirmed");
    }
    if (phase == Phase::watching)
        message = reason;
}

DenonStep::Display DenonStep::show(Face& face, Millis now, bool rehearsal) const {
    Display d;
    const auto* zone = current(now);
    d.status = latest ? "Reading expired" : message;
    face = zone ? denonFace({*zone, {}}) : denonIdle(d.status);
    face.observer.clear();
    face.view = puck::View::step;
    face.detail = "Target  " + dbText(target.db) + " dB";
    face.notice.clear();
    face.warning = false;
    d.note = "Start at " + dbText(start) + " dB";
    switch (phase) {
    case Phase::watching:
        d.canArm = ready(now);
        if (!zone)
            break;
        if (latest->power == denon::Power::standby)
            d.status = "Standby";
        else if (latest->muted == true)
            d.status = "Muted";
        else if (!latest->muted || !latest->volumeDb || latest->input.empty())
            d.status = "Incomplete reading";
        else
            d.status = d.canArm ? "Ready to arm" : "Level differs";
        break;
    case Phase::armed:
        face.controls.volume = ready(now) && now < deadline;
        d.status = "Armed";
        d.note =
            "Turn down within " + std::to_string(now < deadline ? (deadline - now + 999) / 1000 : 0) + " s";
        break;
    case Phase::queued:
    case Phase::verifying:
        d.status = "Checking";
        d.note = "Waiting for the main zone";
        break;
    case Phase::confirmed:
        d.status = "Step confirmed";
        if (zone && zone->power == denon::Power::on && zone->volumeDb && *zone->volumeDb != target.db) {
            // The large number follows the receiver, even after another remote takes over.
            d.status = "Confirmed " + dbText(target.db) + " dB";
            face.detail = "Level changed";
        }
        d.note = zone ? duration + " / controls locked" : "Receiver offline / locked";
        break;
    case Phase::stopped:
        d.status = message;
        d.note = "Check receiver / no retry";
        face.warning = true;
        break;
    }
    face.audio = d.status;
    if (rehearsal) {
        if (d.canArm)
            face.stepAction = Key::armStep;
        if (face.controls.volume) {
            face.stepAction = Key::cancelStep;
            face.audio += "  " + std::to_string((deadline - now + 999) / 1000) + " s";
        }
    }
    return d;
}
} // namespace puck
