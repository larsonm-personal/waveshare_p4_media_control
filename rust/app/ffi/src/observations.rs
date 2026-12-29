//! A complete set of independent, public switch observations. No endpoint,
//! entity name or credential is needed to validate it.
use super::{abi::*, session::State, transfer::Transfer};
use core::mem::size_of;
use puck_policy::assistant::{Binding, Intent, Observation, Permit, Request};
use puck_policy::scene::{PORTS, Power};

fn decode(s: &PkObservation) -> Result<Observation, u32> {
    Ok(Observation {
        source: s.source,
        slot: s.slot,
        started: s.started_ms,
        received: s.received_ms,
        power: match s.power {
            PK_POWER_UNKNOWN => Power::Unknown,
            PK_POWER_ON => Power::On,
            PK_POWER_OFF => Power::Off,
            _ => return Err(PK_STATUS_INVALID),
        },
    })
}

pub(super) fn receive(state: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: the caller pins a feed and an array of fixed-width records.
    let feed = unsafe { t.input::<PkFeed>() }?;
    let items = unsafe { t.slice::<PkObservation>(feed.items, PORTS) }?;
    let now = t.batch.now_ms;
    if items.is_empty() || now < state.now || feed.source == 0 {
        return Err(PK_STATUS_INVALID);
    }
    let output = t.output::<u32>(items.len() * size_of::<u32>())?;
    let mut latest = 0;
    let mut previous = None;
    for item in items {
        if item.source != feed.source
            || item.started_ms > item.received_ms
            || item.received_ms > now
            || item.power > PK_POWER_ON
            || item.slot >= PORTS as u32
            || previous.is_some_and(|n| item.slot <= n)
        {
            return Err(PK_STATUS_INVALID);
        }
        previous = Some(item.slot);
        latest = latest.max(item.received_ms);
    }
    let current = feed.source > state.assistant
        || (feed.source == state.assistant && latest >= state.assistant_at);
    for (i, item) in items.iter().enumerate() {
        let power = if current {
            decode(item)?.current(feed.source, now) as u32
        } else {
            PK_POWER_UNKNOWN
        };
        // SAFETY: all items validated. The output has exactly one tag per item.
        unsafe { output.add(i).write(power) };
    }
    if current {
        state.assistant = feed.source;
        state.assistant_at = latest;
    }
    state.now = now;
    Ok(PkReply::default())
}

/// Called by the serialized owner. It lends only the resolved assignment
/// class, slot and times. A response from a service is never a power sample.
pub(super) fn service(state: &State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    // SAFETY: pointer-free generated record, validated below before use.
    let q = unsafe { t.input::<PkService>() }?;
    let out = t.output::<u32>(size_of::<u32>())?;
    let now = t.batch.now_ms;
    if q.slot >= PORTS as u32 || q.issued > now || q.issued >= q.expires || q.source == 0 {
        return Err(PK_STATUS_INVALID);
    }
    let binding = match q.binding {
        PK_BINDING_ABSENT => Binding::Absent,
        PK_BINDING_SWITCH => Binding::Switch,
        PK_BINDING_LIGHT => Binding::Light,
        PK_BINDING_SCENE => Binding::Scene,
        _ => return Err(PK_STATUS_INVALID),
    };
    let intent = match q.service {
        PK_SERVICE_CHECK => Intent::Check(q.slot),
        PK_SERVICE_ON | PK_SERVICE_OFF => Intent::Set(q.slot, q.service == PK_SERVICE_ON),
        PK_SERVICE_ACTIVATE if q.slot == 0 => Intent::Activate,
        _ => return Err(PK_STATUS_INVALID),
    };
    let seen = if q.seen == PkObservation::default() {
        None
    } else {
        Some(decode(&q.seen)?)
    };
    let (expected, check_since) = match (q.origin, q.operation) {
        (PK_ORIGIN_DIRECT, 1..) => (state.direct.assignment(q.operation, q.source, now), None),
        (PK_ORIGIN_SCENE, 0) if seen.is_none() => (state.scene.assignment(now), Some(q.issued)),
        (PK_ORIGIN_GUARDED, 0) if seen.is_some() => (state.scene.assignment(now), Some(q.issued)),
        _ => return Err(PK_STATUS_INVALID),
    };
    let request = Request {
        binding,
        intent,
        source: q.source,
        expires: q.expires,
        check_since,
    };
    let verdict = match request.permit(now, expected, seen) {
        Permit::Refuse => PK_GATE_REFUSE,
        Permit::Read => PK_GATE_READ,
        Permit::Write => PK_GATE_WRITE,
        Permit::Unchanged => PK_GATE_UNCHANGED,
    };
    // SAFETY: one disjoint, checked result slot.
    unsafe { out.write(verdict) };
    Ok(PkReply::default())
}
