use super::{abi::*, session::State, transfer::Transfer};
use core::mem::size_of;
use puck_policy::direct::{Effect, Event, Input, Outcome, Sample, Target};

fn parse(i: &PkDirect, now: u64) -> Result<Input, u32> {
    if i.reserved != 0
        || i.started > now
        || i.on > 1
        || i.available > 1
        || i.limit == 0
        || i.timeout == 0
        || (i.event != PK_BUTTON_SELECT && (i.goal != 0 || i.target != 0 || i.on != 0))
    {
        return Err(PK_STATUS_INVALID);
    }
    let sample = match i.sample {
        PK_SAMPLE_MISSING => Sample::Missing,
        PK_SAMPLE_CHANGED => Sample::Changed,
        PK_SAMPLE_BLOCKED => Sample::Blocked,
        PK_SAMPLE_DIFFERENT => Sample::Different,
        PK_SAMPLE_MATCHES => Sample::Matches,
        _ => return Err(PK_STATUS_INVALID),
    };
    let event = match i.event {
        PK_BUTTON_SELECT => Event::Select(match i.goal {
            PK_GOAL_COMPRESSION if i.target < 5 && i.on == 0 => Target::Compression(i.target),
            PK_GOAL_OUTLET if i.target < puck_policy::scene::PORTS as u32 => Target::Outlet {
                slot: i.target,
                on: i.on != 0,
            },
            _ => return Err(PK_STATUS_INVALID),
        }),
        PK_BUTTON_OBSERVE => Event::Observe,
        PK_BUTTON_RETRY => Event::Retry,
        PK_BUTTON_CHECKED => Event::Checked,
        PK_BUTTON_SENT => Event::Sent,
        PK_BUTTON_UNCERTAIN => Event::Uncertain,
        PK_BUTTON_REFUSED => Event::Refused,
        PK_BUTTON_CANCEL => Event::Cancel,
        PK_BUTTON_LIGHT => Event::Light,
        PK_BUTTON_ACCEPTED => Event::Accepted,
        PK_BUTTON_DENIED => Event::Denied,
        PK_BUTTON_LOST => Event::Lost,
        PK_BUTTON_RESET => Event::Reset,
        PK_BUTTON_LIGHT_TICK => Event::LightTick,
        _ => return Err(PK_STATUS_INVALID),
    };
    let receipt = matches!(
        event,
        Event::Checked
            | Event::Sent
            | Event::Uncertain
            | Event::Refused
            | Event::Accepted
            | Event::Denied
            | Event::Lost
    );
    if receipt != (i.operation != 0) {
        return Err(PK_STATUS_INVALID);
    }
    Ok(Input {
        now,
        event,
        sample,
        source: i.source,
        operation: i.operation,
        started: i.started,
        limit: i.limit,
        timeout: i.timeout,
        available: i.available != 0,
    })
}

pub(super) fn step(state: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    let now = t.batch.now_ms;
    if now < state.now {
        return Err(PK_STATUS_INVALID);
    }
    // SAFETY: the native caller pins one initialized record of primitive values.
    let i = parse(unsafe { t.input::<PkDirect>() }?, now)?;
    let output = t.output::<PkDirectReport>(size_of::<PkDirectReport>())?;
    let r = state.direct.advance(i);
    state.now = now;
    let report = PkDirectReport {
        operation: r.operation,
        light: r.light,
        wait: r.wait.unwrap_or(0),
        notice: r.notice,
        lights_notice: r.lights_notice,
        attempt: r.attempt,
        replaced: r.replaced.into(),
        selected: r.selected.into(),
        scheduled: r.wait.is_some().into(),
        effect: match r.effect {
            Effect::None => PK_DISPATCH_NONE,
            Effect::Check => PK_DISPATCH_CHECK,
            Effect::Write => PK_DISPATCH_WRITE,
            Effect::Activate => PK_DISPATCH_ACTIVATE,
        },
        outcome: match r.outcome {
            Outcome::None => PK_OUTCOME_NONE,
            Outcome::Already => PK_OUTCOME_ALREADY,
            Outcome::Confirmed => PK_OUTCOME_CONFIRMED,
            Outcome::Changed => PK_OUTCOME_CHANGED,
            Outcome::Blocked => PK_OUTCOME_BLOCKED,
            Outcome::Unavailable => PK_OUTCOME_UNAVAILABLE,
            Outcome::Refused => PK_OUTCOME_REFUSED,
            Outcome::Timeout => PK_OUTCOME_TIMEOUT,
            Outcome::Cancelled => PK_OUTCOME_CANCELLED,
            Outcome::Accepted => PK_OUTCOME_ACCEPTED,
            Outcome::Denied => PK_OUTCOME_DENIED,
            Outcome::Lost => PK_OUTCOME_LOST,
            Outcome::Ignored => PK_OUTCOME_IGNORED,
        },
    };
    // SAFETY: aligned, exclusive output with exactly one record, checked before mutation.
    unsafe { output.write(report) };
    Ok(PkReply::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_wrong_event_shapes() {
        let mut i = PkDirect {
            goal: PK_GOAL_COMPRESSION,
            event: PK_BUTTON_SELECT,
            limit: 2,
            timeout: 500,
            ..Default::default()
        };
        assert!(parse(&i, 10).is_ok());
        i.target = 5;
        assert!(parse(&i, 10).is_err());
        i.target = 0;
        i.event = PK_BUTTON_CHECKED;
        assert!(parse(&i, 10).is_err());
        i.goal = 0;
        assert!(parse(&i, 10).is_err());
        i.operation = 1;
        assert!(parse(&i, 10).is_ok());
        i.started = 11;
        assert!(parse(&i, 10).is_err());
        i.started = 0;
        i.sample = u32::MAX;
        assert!(parse(&i, 10).is_err());
    }
}
