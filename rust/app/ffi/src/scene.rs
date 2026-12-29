//! Synchronous binding to resolved scene targets. The owner pins an immutable
//! target and its switch vectors until the returned run id is replaced.
use super::{abi::*, session::State, transfer::Transfer};
use core::mem::size_of;
use puck_policy::scene::*;

const SETTINGS: usize = 8; // five families, plus the two codec alternatives

fn check(value: bool) -> Result<(), u32> {
    if value {
        Ok(())
    } else {
        Err(PK_STATUS_INVALID)
    }
}
fn power(value: u32) -> Power {
    match value {
        PK_POWER_ON => Power::On,
        PK_POWER_OFF => Power::Off,
        _ => Power::Unknown,
    }
}
fn command(value: PkAction) -> Result<Command, u32> {
    let device = match value.device {
        PK_DEVICE_NONE => Device::None,
        PK_DEVICE_RECEIVER => Device::Receiver,
        PK_DEVICE_TV => Device::Tv,
        PK_DEVICE_INPUT => Device::Input,
        PK_DEVICE_OUTLET => Device::Outlet,
        PK_DEVICE_AUDIO => Device::Audio,
        PK_DEVICE_TV_INPUT => Device::TvInput,
        _ => return Err(PK_STATUS_INVALID),
    };
    check(
        value.power <= PK_POWER_ON
            && value.slot < PORTS as u32
            && value.group <= u16::MAX as u32
            && value.setting <= u16::MAX as u32
            && value.flags & !(PK_ACTION_OPTIONAL | PK_ACTION_INPUT) == 0,
    )?;
    Ok(Command {
        device,
        power: power(value.power),
        slot: value.slot as u8,
        optional: value.flags & PK_ACTION_OPTIONAL != 0,
        named_input: value.flags & PK_ACTION_INPUT != 0,
        group: value.group as u16,
        setting: value.setting as u16,
    })
}
fn observed(x: PkSeen, now: u64) -> Observed {
    let time = Sample {
        started: (x.present != 0).then_some(x.started),
        stable: x.stable,
    };
    Observed {
        value: if time.fresh(now, MAX_AGE) {
            power(x.power)
        } else {
            Power::Unknown
        },
        time,
    }
}
struct Snapshot<'a> {
    before: &'a [PkSwitch],
    after: &'a [PkSwitch],
    guard: &'a [PkSwitch],
    outlets: &'a [PkSeen],
    seen: Readings<'a>,
    now: u64,
}
impl World for Snapshot<'_> {
    fn tasks(&self, stage: Stage) -> impl Iterator<Item = Task> + Clone {
        let list = match stage {
            Stage::Entry => self.before,
            Stage::After => self.after,
            Stage::Guard => self.guard,
        };
        list.iter().map(|x| Task {
            slot: x.slot as u8,
            power: power(x.power),
            optional: x.required == 0,
            group: x.group as u16,
            settle: x.settle.into(),
        })
    }
    fn outlet(&self, slot: u8) -> Observed {
        self.outlets
            .get(usize::from(slot))
            .map(|x| observed(*x, self.now))
            .unwrap_or_default()
    }
    fn seen(&self) -> Readings<'_> {
        self.seen
    }
}

fn snapshot<'a>(t: &Transfer<'a>, q: &PkScene) -> Result<(Plan, Snapshot<'a>), u32> {
    let now = t.batch.now_ms;
    let p = &q.plan;
    let limits = Limits::new(p.timeout, p.attempts).ok_or(PK_STATUS_INVALID)?;
    check(
        p.receiver <= PK_POWER_ON
            && p.tv <= PK_POWER_ON
            && p.linked <= 1
            && p.skip <= 1
            && q.source_current <= 1
            && q.selected < u16::MAX.into()
            && p.settings <= 64,
    )?;
    let tasks = |bytes, guard: bool| -> Result<&'a [PkSwitch], u32> {
        // SAFETY: all three lists are native arrays of resolved switch targets.
        let items = unsafe { t.slice::<PkSwitch>(bytes, PORTS) }?;
        for x in items {
            check(
                x.slot < PORTS as u32
                    && (1..=2).contains(&x.power)
                    && x.group <= u16::MAX as u32
                    && x.required <= 1
                    && (!guard || (x.required == 1 && x.power == PK_POWER_OFF && x.settle == 0)),
            )?;
        }
        Ok(items)
    };
    // SAFETY: the host supplies a contiguous snapshot, indexed by resolved slot.
    let outlets = unsafe { t.slice::<PkSeen>(q.outlets, PORTS) }?;
    for v in outlets.iter().chain([
        &q.power,
        &q.television,
        &q.input_time,
        &q.tv_time,
        &q.codec_time,
    ]) {
        check(v.present <= 1 && v.power <= PK_POWER_ON)?;
    }
    let input = t.text(q.input, 256)?;
    let port = t.text(q.port, 256)?;
    let input_time = observed(q.input_time, now).time;
    let tv_time = observed(q.tv_time, now).time;
    let seen = Readings {
        receiver: observed(q.power, now),
        tv: observed(q.television, now),
        input_time,
        tv_time,
        input: if input_time.fresh(now, MAX_AGE) {
            input
        } else {
            ""
        },
        tv_port: if tv_time.fresh(now, MAX_AGE) {
            port
        } else {
            ""
        },
        target_input: t.text(p.input, 256)?,
        target_port: t.text(p.port, 256)?,
    };
    Ok((
        Plan {
            receiver: power(p.receiver),
            tv: power(p.tv),
            check_input: !seen.target_input.is_empty(),
            check_port: !seen.target_port.is_empty(),
            linked: p.linked != 0,
            lead: p.lead,
            limits,
            settings: p.settings,
        },
        Snapshot {
            seen,
            before: tasks(p.before, false)?,
            after: tasks(p.after, false)?,
            guard: tasks(p.guard, true)?,
            outlets,
            now,
        },
    ))
}

fn audio<'a>(
    t: &Transfer<'a>,
    q: &PkScene,
    seen: &Readings<'_>,
    output: &'a mut [Choice; SETTINGS],
) -> Result<AudioFacts<'a>, u32> {
    let expected = t.text(q.expected, 256)?;
    let actual = t.text(q.actual, 256)?;
    let now = t.batch.now_ms;
    let stamp = observed(q.codec_time, now).time;
    let rule = (!expected.is_empty()).then_some(Rule {
        expected,
        observed: if actual == t.text(q.signal_codec, 256)? {
            actual
        } else {
            ""
        },
        stamp,
        skip_unknown: q.plan.skip != 0,
    });
    // SAFETY: option/tag pairs are borrowed only until this poll returns.
    let settings = unsafe { t.slice::<PkSound>(q.choices, SETTINGS) }?;
    // Only the match verdict crosses the boundary. Both the hardware
    // receiver and the offline peer already own the typed Denon reading.
    for (i, setting) in settings.iter().enumerate() {
        check(
            matches!(
                setting.property,
                PK_PROP_AUDIO_MODE
                    | PK_PROP_LOUDNESS
                    | PK_PROP_COMPRESSION
                    | PK_PROP_DYNAMIC_EQ
                    | PK_PROP_DYNAMIC_VOLUME
            ) && setting.setting > 0
                && setting.setting < u16::MAX.into()
                && setting.branch <= PK_BRANCH_ELSE,
        )?;
        output[i] = Choice {
            setting: setting.setting as u16,
            matched: match setting.matched {
                -1 => None,
                0 => Some(false),
                1 => Some(true),
                _ => return Err(PK_STATUS_INVALID),
            },
            branch: match setting.branch {
                PK_BRANCH_THEN => Branch::Then,
                PK_BRANCH_ELSE => Branch::Else,
                _ => Branch::None,
            },
        };
    }
    let source_current = q.source_current != 0
        && seen.receiver.value == Power::On
        && seen.input_time.at_least(seen.receiver.time.stable)
        && seen.input_time.fresh(now, MAX_AGE);
    Ok(AudioFacts {
        source_current,
        rule,
        choices: &output[..settings.len()],
        selected: q.selected as u16,
    })
}

#[cfg(feature = "device")]
pub(super) fn step(state: &mut State, t: &Transfer<'_>) -> Result<PkReply, u32> {
    t.bare()?;
    let b = t.batch;
    if b.kind == PK_EVENT_SCENE_CANCEL {
        check(b.payload.bytes == 0 && b.output.bytes == 0)?;
        state.scene.cancel();
        return Ok(PkReply::default());
    }
    let out = t.output::<PkDecision>(size_of::<PkDecision>())?;
    // SAFETY: this event accepts only the fixed-size scene exchange.
    let q = unsafe { t.input::<PkScene>() }?;
    let result = evaluate(state, t, q, b.kind)?;
    // SAFETY: output checked before evaluating a step.
    unsafe { out.write(result) };
    Ok(PkReply::default())
}

// A dry run is a separate DOCUMENTS session. No device event is
// accepted in that mode, and there is no delivery queue or callback.
pub(super) fn dry(
    state: &mut State,
    t: &mut Transfer<'_>,
    doc: &PkDocument,
) -> Result<PkDocumentReport, u32> {
    check(
        doc.version == PK_FORMAT_DOCUMENTS
            && doc.section == PK_SECTION_VALUE
            && doc.text == PkBytes::default()
            && doc.index == PkBuffer::default()
            && doc.decoded == PkBuffer::default()
            && (if doc.operation == PK_DOCUMENT_COMPARE {
                doc.flags == 0
            } else {
                matches!(
                    doc.flags,
                    PK_EVENT_SCENE_START | PK_EVENT_SCENE_POLL | PK_EVENT_SCENE_CANCEL
                )
            }),
    )?;
    let mut report = PkDocumentReport {
        base: doc.base,
        ..Default::default()
    };
    if doc.base != doc.expected {
        report.diagnostic = PK_DIAGNOSTIC_STALE;
        return Ok(report);
    }
    if doc.flags == PK_EVENT_SCENE_CANCEL {
        check(doc.facts == PkBytes::default() && doc.output == PkBuffer::default())?;
        state.scene.cancel();
        return Ok(report);
    }
    let comparison = doc.operation == PK_DOCUMENT_COMPARE;
    let count = if comparison {
        t.reserve::<PkComparison>(0, doc.output, 1)?
    } else {
        t.reserve::<PkDecision>(0, doc.output, 1)?
    };
    if count != 1 {
        return Err(PK_STATUS_CAPACITY);
    }
    // SAFETY: output is reserved before any embedded read. All nested
    // arrays are checked by snapshot and audio and are never retained.
    let [scene] = unsafe { t.slice::<PkScene>(doc.facts, 1) }? else {
        return Err(PK_STATUS_INVALID);
    };
    if comparison {
        check(
            scene.run == 0
                && scene.selected == 0
                && scene.waiting == PkAction::default()
                && scene.choices == PkBytes::default(),
        )?;
        let (plan, world) = snapshot(t, scene)?;
        let mut buffer = [Choice::default(); SETTINGS];
        let facts = audio(t, scene, &world.seen, &mut buffer)?;
        let result = compare(plan, &world.seen, &facts, t.batch.now_ms);
        // SAFETY: this is a complete, reserved comparison with no effect or run fields.
        unsafe {
            doc.output.data.cast::<PkComparison>().write(PkComparison {
                guard: result.guard.into(),
                input_current: result.input_current.into(),
                input_matches: result.input_matches.into(),
                port_matches: result.port_matches.into(),
                audio_current: result.audio_current.into(),
                branch: result.branch as u32,
            })
        };
        report.bytes = size_of::<PkComparison>() as u32;
        return Ok(report);
    }
    let result = evaluate(state, t, scene, doc.flags)?;
    // SAFETY: there is exactly one aligned decision, disjoint from the report.
    unsafe { doc.output.data.cast::<PkDecision>().write(result) };
    report.bytes = size_of::<PkDecision>() as u32;
    Ok(report)
}

fn evaluate(
    state: &mut State,
    t: &Transfer<'_>,
    q: &PkScene,
    kind: u32,
) -> Result<PkDecision, u32> {
    let b = t.batch;
    check(b.now_ms >= state.now)?;
    let (plan, world) = snapshot(t, q)?;
    let branch = if kind == PK_EVENT_SCENE_START {
        check(q.run == 0)?;
        let run = state.run.checked_add(1).ok_or(PK_STATUS_CAPACITY)?;
        state.scene.start(plan, &world, b.now_ms);
        state.run = run;
        Branch::None
    } else {
        check(q.run != 0 && state.run == q.run && state.scene.active())?;
        let waiting = command(q.waiting)?;
        let mut choices = [Choice::default(); SETTINGS];
        let facts = audio(t, q, &world.seen, &mut choices)?;
        state.scene.poll(&world, b.now_ms, waiting, &facts).1
    };
    state.now = b.now_ms;
    let current = state.scene.current;
    let cmd = current.command;
    let action = PkAction {
        device: cmd.device as u32,
        power: cmd.power as u32,
        slot: cmd.slot.into(),
        flags: (u32::from(cmd.optional) * PK_ACTION_OPTIONAL)
            | (u32::from(cmd.named_input) * PK_ACTION_INPUT),
        group: cmd.group.into(),
        setting: cmd.setting.into(),
    };
    Ok(PkDecision {
        run: state.run,
        remaining: current.remaining,
        action,
        phase: current.phase as u32,
        attempt: current.attempt,
        branch: branch as u32,
        active: state.scene.active().into(),
    })
}
