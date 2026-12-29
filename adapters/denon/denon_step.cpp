#include "denon_step.h"
#include "denon_face.h"
#include <puck_session.hpp>
#include <utility>

namespace puck {
DenonStep::DenonStep(double startDb, puck::OutputLog log) : output(std::move(log)), start(startDb) {
    report = abi::oneStep(*owner, PK_TRIAL_START, 0, 0, start);
    validStart = report.outcome != PK_TRIAL_OUTCOME_INVALID;
    target.db = report.target * 0.5;
    if (!validStart) {
        message = "Invalid level";
        return;
    }
    output.line(0, "Denon step trial. One guarded HTTP write, no write retries.");
}

void DenonStep::arm(Millis now) {
    receive(abi::oneStep(*owner, PK_TRIAL_ARM, now), now);
}
void DenonStep::cancel() {
    receive(abi::oneStep(*owner, PK_TRIAL_CANCEL, 0), 0);
}
void DenonStep::turn(int steps, Millis now) {
    receive(abi::oneStep(*owner, PK_TRIAL_TURN, now, steps), now);
}

// Include any poll already in flight when the user turned the dial. A later
// observation must not replace the elapsed time of the original decision.
void DenonStep::result(Millis now, const std::string& detail) {
    if (!duration.empty()) {
        // A guard may report that nothing was sent after the UI timed out.
        output.line(now, detail);
        return;
    }
    duration = std::to_string(now - report.requested) + " ms";
    output.line(now, detail + " (" + duration + " from gesture)");
}

void DenonStep::tick(Millis now) {
    receive(abi::oneStep(*owner, PK_TRIAL_TICK, now), now);
}

std::optional<DenonStep::Step> DenonStep::dispatch(Millis now) {
    receive(abi::oneStep(*owner, PK_TRIAL_DISPATCH, now), now);
    if (report.outcome != PK_TRIAL_OUTCOME_DISPATCH || !latest)
        return {};
    const auto input = denon::inputFromName(latest->input);
    output.line(now, std::string("Checking Denon ") + (input ? denon::name(*input) : "main zone") +
                         " before one step from " + dbText(start) + " to " + dbText(target.db) + " dB");
    return Step{*latest, target, report.deadline - now};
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
    const auto next =
        abi::oneStep(*owner, PK_TRIAL_OBSERVE, now, 0, 0, &zone, latest ? &*latest : nullptr, started);
    // The same observation may expire the trial and provide a later level.
    // Report the original timeout first, without treating late data as an ack.
    const bool locked = report.phase == PK_TRIAL_PHASE_STOPPED || report.phase == PK_TRIAL_PHASE_CONFIRMED ||
                        next.outcome == PK_TRIAL_OUTCOME_TIMEOUT;
    const bool changed = next.replace && locked && denon::canReadSignal(zone) && zone.volumeDb &&
                         (!latest || latest->volumeDb != zone.volumeDb);
    if (next.replace)
        latest = zone;
    receive(next, now, next.expired ? "Reading expired" : "");
    if (changed)
        output.line(now, "Denon now reports " + dbText(*zone.volumeDb) + " dB. Controls locked.");
}

void DenonStep::skipped(Millis now) {
    receive(abi::oneStep(*owner, PK_TRIAL_SKIPPED, now), now);
}
void DenonStep::failed(const std::string& reason, Millis now) {
    receive(abi::oneStep(*owner, PK_TRIAL_FAILURE, now), now, reason);
}

// Only the typed main zone, native send and presentation stay here. The
// trial session determines dispatch eligibility, deadlines and all retries.
void DenonStep::receive(PkTrialReport next, Millis now, const std::string& failure) {
    report = next;
    if (!report.valid_until)
        latest.reset();
    if (report.phase == PK_TRIAL_PHASE_WATCHING && !failure.empty())
        message = failure;
    switch (report.outcome) {
    case PK_TRIAL_OUTCOME_ARMED:
        output.line(now, "Armed one downward step");
        return;
    case PK_TRIAL_OUTCOME_TIMEOUT:
        result(now, "Denon confirmation timed out. No write retry.");
        break;
    case PK_TRIAL_OUTCOME_CONFIRMED:
        result(now, "Denon confirmed " + dbText(target.db) + " dB");
        return;
    case PK_TRIAL_OUTCOME_READ_AGAIN:
        output.line(now, "Scheduled readback retry " + std::to_string(report.retries) + "/2 in " +
                             std::to_string(report.next_read - now) + " ms. No write retry.");
        return;
    case PK_TRIAL_OUTCOME_UNCONFIRMED:
        result(now, "Denon level not confirmed. No write retry.");
        break;
    case PK_TRIAL_OUTCOME_CHANGED_SOURCE:
        result(now, "Denon source, mode or mute changed. No write retry.");
        break;
    case PK_TRIAL_OUTCOME_SKIPPED:
        result(now, "Denon guard rejected the change. No step sent.");
        message = "No step sent";
        return;
    case PK_TRIAL_OUTCOME_FAILED:
        result(now, "Denon request failed. No write retry. " + failure + ".");
        break;
    default:
        return;
    }
    message = "Not confirmed";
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
    const auto deadline = report.deadline;
    switch (report.phase) {
    case PK_TRIAL_PHASE_WATCHING:
        d.canArm = zone && report.can_arm;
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
    case PK_TRIAL_PHASE_ARMED:
        face.controls.volume = zone && report.at_start && now < deadline;
        d.status = "Armed";
        d.note =
            "Turn down within " + std::to_string(now < deadline ? (deadline - now + 999) / 1000 : 0) + " s";
        break;
    case PK_TRIAL_PHASE_QUEUED:
    case PK_TRIAL_PHASE_CHECKING:
        d.status = "Checking";
        d.note = "Waiting for the main zone";
        break;
    case PK_TRIAL_PHASE_CONFIRMED:
        d.status = "Step confirmed";
        if (zone && zone->power == denon::Power::on && zone->volumeDb && *zone->volumeDb != target.db) {
            // The large number follows the receiver, even after another remote takes over.
            d.status = "Confirmed " + dbText(target.db) + " dB";
            face.detail = "Level changed";
        }
        d.note = zone ? duration + " / controls locked" : "Receiver offline / locked";
        break;
    case PK_TRIAL_PHASE_STOPPED:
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
