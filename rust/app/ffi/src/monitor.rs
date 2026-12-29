use super::{abi::*, session::State, transfer::Transfer};
use core::mem::size_of;
use puck_policy::{
    monitor::{Event, Phase},
    scene::Power,
};

const _: () = assert!(puck_policy::monitor::CHANGES == PK_MONITOR_LIMIT_CHANGES);

pub(super) fn step(state: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: generated input consists entirely of unsigned integers.
    let q = unsafe { t.input::<PkMonitor>() }?;
    let output = t.output::<PkMonitoring>(size_of::<PkMonitoring>())?;
    let now = t.batch.now_ms;
    let sampled = q.sampled;
    if sampled > now
        || q.route.owner != 0
        || q.route.assistant != 0
        || (!matches!(q.event, PK_MONITOR_WATCH | PK_MONITOR_UPDATE)
            && q.route != PkEpoch::default())
    {
        return Err(PK_STATUS_INVALID);
    }
    let event = match (q.event, sampled, q.value) {
        (PK_MONITOR_WATCH, 0, 0) => Event::Watch((&q.route).into()),
        (PK_MONITOR_UPDATE, _, 0) => Event::Update {
            route: (&q.route).into(),
            sampled,
        },
        (PK_MONITOR_STOP, 0, 0) => Event::Stop,
        (PK_MONITOR_START, 0, 0..=1) => Event::Start {
            compare: q.value == 1,
        },
        (PK_MONITOR_RECEIVER, 1.., _) => Event::Receiver {
            sampled,
            power: match q.value {
                PK_POWER_OFF => Power::Off,
                PK_POWER_ON => Power::On,
                PK_POWER_UNKNOWN => Power::Unknown,
                _ => return Err(PK_STATUS_INVALID),
            },
        },
        (PK_MONITOR_COMPARISON, 1.., 0) => Event::Comparison { sampled },
        (PK_MONITOR_TICK, 0, 0) => Event::Tick,
        (PK_MONITOR_FINISH, 0, 0) => Event::Finish,
        (PK_MONITOR_DISCARD, 0, 0) => Event::Discard,
        _ => return Err(PK_STATUS_INVALID),
    };
    let status = state.diagnostics.advance(now, event);
    let report = PkMonitoring {
        origin: status.origin,
        until: status.until,
        expires: status.expires,
        samples: status.samples,
        changes: status.changes,
        phase: match status.phase {
            Phase::Idle => PK_CAPTURE_IDLE,
            Phase::Waiting => PK_CAPTURE_WAITING,
            Phase::Recording => PK_CAPTURE_RECORDING,
            Phase::Finished => PK_CAPTURE_FINISHED,
        },
        watching: status.watching.into(),
    };
    // SAFETY: one exact result validated before advancing either observer.
    unsafe { output.write(report) };
    Ok(PkReply::default())
}
