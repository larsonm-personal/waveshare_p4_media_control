//! Only PK_MODE_DEMO can reach this local, synthetic receiver.
use super::{
    abi::*,
    session::{State, Volume},
    transfer::Transfer,
};
use core::mem::size_of;
use puck_policy::rehearsal::{Command, Event, Level, STALE_MS, TIMEOUT_MS};

const _: () = assert!(
    TIMEOUT_MS == PK_ENCODER_TIME_TIMEOUT as u64 && STALE_MS == PK_ENCODER_TIME_STALE as u64
);

pub(super) fn update(s: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: one checked record. All fields are integers.
    let r = unsafe { t.input::<PkEncoder>() }?;
    let dst = t.output::<PkAdjustment>(size_of::<PkAdjustment>())?;
    let Volume::Demo(encoder) = &mut s.control else {
        return Err(PK_STATUS_UNAVAILABLE);
    };
    if (r.kind != PK_ENCODER_SELECT && (r.floor != 0 || r.ceiling != 0))
        || (r.kind != PK_ENCODER_POLL && (r.flags != 0 || r.level != 0))
        || (!matches!(r.kind, PK_ENCODER_TURN | PK_ENCODER_WAKE) && r.steps != 0)
    {
        return Err(PK_STATUS_INVALID);
    }
    let event = match r.kind {
        PK_ENCODER_SELECT
            if (-160..=0).contains(&r.floor) && r.floor < r.ceiling && r.ceiling <= 0 =>
        {
            Event::Select {
                floor: r.floor,
                ceiling: r.ceiling,
            }
        }
        PK_ENCODER_CLEAR => Event::Clear,
        PK_ENCODER_TURN | PK_ENCODER_WAKE => Event::Turn {
            steps: r.steps,
            waking: r.kind == PK_ENCODER_WAKE,
        },
        PK_ENCODER_TOGGLE => Event::Toggle,
        PK_ENCODER_POLL if r.flags == 0 && r.level == 0 => Event::Poll(None),
        PK_ENCODER_POLL
            if r.flags & PK_ENCODER_FLAG_KNOWN != 0
                && r.flags & !3 == 0
                && (-160..=36).contains(&r.level) =>
        {
            Event::Poll(Some(Level {
                half_db: r.level,
                muted: r.flags & PK_ENCODER_FLAG_MUTED != 0,
            }))
        }
        _ => return Err(PK_STATUS_INVALID),
    };
    let d = encoder
        .update(event, t.batch.now_ms)
        .ok_or(PK_STATUS_INVALID)?;
    let (change, value) = match d.change {
        Some(Command::Volume(value)) => (PK_EFFECT_SET_VOLUME, value),
        Some(Command::Mute(value)) => (PK_EFFECT_SET_MUTE, value.into()),
        None => (PK_EFFECT_NONE, 0),
    };
    let flags = (u32::from(d.confirmed.is_some()) * PK_ENCODER_FLAG_KNOWN)
        | (u32::from(d.confirmed.is_some_and(|l| l.muted)) * PK_ENCODER_FLAG_MUTED)
        | (u32::from(d.target.is_some_and(|l| l.muted)) * PK_ENCODER_FLAG_TARGET_MUTE)
        | (u32::from(d.wake.is_some()) * PK_ENCODER_FLAG_WAKE)
        | (u32::from(d.pending) * PK_ENCODER_FLAG_PENDING)
        | (u32::from(d.waiting) * PK_ENCODER_FLAG_WAITING)
        | (u32::from(d.accepted) * PK_ENCODER_FLAG_ACCEPTED);
    // SAFETY: the entire result is reserved before mutating the demo.
    unsafe {
        dst.write(PkAdjustment {
            flags,
            seen: d.confirmed.map_or(0, |l| l.half_db),
            target: d.target.map_or(0, |l| l.half_db),
            delta: d.wake.unwrap_or_default(),
            change,
            value,
        })
    };
    Ok(PkReply::default())
}
