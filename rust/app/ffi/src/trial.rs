use super::{
    abi::*,
    session::{State, Volume},
    transfer::Transfer,
};
use core::mem::size_of;
use puck_policy::trial::{Event, Outcome, Phase, Reading};

pub(super) fn update(s: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: flat integer record with no pointers or native enum values.
    let r = unsafe { t.input::<PkTrial>() }?;
    let dst = t.output::<PkTrialReport>(size_of::<PkTrialReport>())?;
    let Volume::Trial(trial) = &mut s.control else {
        return Err(PK_STATUS_UNAVAILABLE);
    };
    if (r.kind != PK_TRIAL_OBSERVE && (r.sampled != 0 || r.flags != 0))
        || (r.kind != PK_TRIAL_TURN && r.steps != 0)
        || r.flags & !7 != 0
        || (r.kind != PK_TRIAL_START && r.flags & PK_TRIAL_FLAG_KNOWN == 0 && r.level != 0)
        || !(-160..=36).contains(&r.level)
    {
        return Err(PK_STATUS_INVALID);
    }
    let event = match r.kind {
        PK_TRIAL_START => Event::Start(r.level),
        PK_TRIAL_ARM => Event::Arm,
        PK_TRIAL_CANCEL => Event::Cancel,
        PK_TRIAL_TURN => Event::Turn(r.steps),
        PK_TRIAL_TICK => Event::Tick,
        PK_TRIAL_DISPATCH => Event::Dispatch,
        PK_TRIAL_OBSERVE => Event::Observe(Reading {
            sampled: r.sampled,
            half_db: (r.flags & PK_TRIAL_FLAG_KNOWN != 0).then_some(r.level),
            audible: r.flags & PK_TRIAL_FLAG_AUDIBLE != 0,
            same_source: r.flags & PK_TRIAL_FLAG_SAME != 0,
        }),
        PK_TRIAL_SKIPPED => Event::Skipped,
        PK_TRIAL_FAILURE => Event::Failure,
        _ => return Err(PK_STATUS_INVALID),
    };
    let result = trial
        .apply(event, t.batch.now_ms)
        .ok_or(PK_STATUS_INVALID)?;
    let phase = match result.phase {
        Phase::New => PK_TRIAL_PHASE_NEW,
        Phase::Watching => PK_TRIAL_PHASE_WATCHING,
        Phase::Armed => PK_TRIAL_PHASE_ARMED,
        Phase::Queued => PK_TRIAL_PHASE_QUEUED,
        Phase::Checking => PK_TRIAL_PHASE_CHECKING,
        Phase::Confirmed => PK_TRIAL_PHASE_CONFIRMED,
        Phase::Stopped => PK_TRIAL_PHASE_STOPPED,
    };
    let outcome = match result.outcome {
        Outcome::None => PK_TRIAL_OUTCOME_NONE,
        Outcome::Invalid => PK_TRIAL_OUTCOME_INVALID,
        Outcome::Armed => PK_TRIAL_OUTCOME_ARMED,
        Outcome::Dispatch => PK_TRIAL_OUTCOME_DISPATCH,
        Outcome::Timeout => PK_TRIAL_OUTCOME_TIMEOUT,
        Outcome::Confirmed => PK_TRIAL_OUTCOME_CONFIRMED,
        Outcome::ReadAgain => PK_TRIAL_OUTCOME_READ_AGAIN,
        Outcome::Unconfirmed => PK_TRIAL_OUTCOME_UNCONFIRMED,
        Outcome::ChangedSource => PK_TRIAL_OUTCOME_CHANGED_SOURCE,
        Outcome::Failed => PK_TRIAL_OUTCOME_FAILED,
        Outcome::Skipped => PK_TRIAL_OUTCOME_SKIPPED,
    };
    // SAFETY: one complete output after validating the entire request.
    unsafe {
        dst.write(PkTrialReport {
            deadline: result.deadline,
            next_read: result.next_read,
            valid_until: result.valid_until,
            requested: result.requested,
            phase,
            target: result.target,
            outcome,
            retries: result.retries.into(),
            at_start: result.at_start.into(),
            replace: result.replace.into(),
            expired: result.expired.into(),
            can_arm: (result.phase == Phase::Watching && result.at_start).into(),
        })
    };
    Ok(PkReply::default())
}
