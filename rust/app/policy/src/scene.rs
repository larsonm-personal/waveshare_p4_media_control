//! Product ordering on top of the reusable guard and retry primitives.
//! Resolved targets are borrowed by revision. No labels or transport handles
//! live in the runner, and a poll can produce at most one write.
mod audio;
pub use audio::*;
mod evidence;
pub use evidence::*;
mod lifecycle;
pub use lifecycle::*;

mod retry;
use guarded_sequence::{Budget, Gate, Window, hold};
pub use guarded_sequence::{Limits, Sample};
use retry::Outlets;

// Each distinct role occupies > 32 bytes in a single 8192-byte switch
// document, before any groups or references. Do not size from discovery.
pub const PORTS: usize = 256;
pub const MAX_AGE: u64 = 5000;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum Power {
    #[default]
    Unknown,
    Off,
    On,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum Device {
    #[default]
    None,
    Receiver,
    Tv,
    Input,
    Outlet,
    Audio,
    TvInput,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum Phase {
    #[default]
    Ready,
    Send,
    Confirming,
    Missing,
    Settling,
    Lead,
    Finishing,
    Skipped,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Command {
    pub device: Device,
    pub power: Power,
    pub slot: u8,
    pub optional: bool,
    pub named_input: bool,
    pub group: u16,
    pub setting: Option<AudioSetting>,
}
impl Command {
    fn device(device: Device) -> Self {
        Self {
            device,
            ..Self::default()
        }
    }
    fn power(device: Device, power: Power) -> Self {
        Self {
            power,
            ..Self::device(device)
        }
    }
    fn audio(setting: AudioSetting) -> Self {
        Self {
            setting: Some(setting),
            ..Self::device(Device::Audio)
        }
    }
    fn unresolved(self, seen: &Readings<'_>, audio: Option<AudioSetting>) -> bool {
        match self.device {
            Device::Input => {
                self.named_input && (seen.receiver.value != Power::On || !seen.input_matches())
            }
            Device::Audio => audio.is_none() || self.setting == audio,
            Device::Receiver => self.power != Power::Unknown && seen.receiver.value != self.power,
            Device::Tv => self.power != Power::Unknown && seen.tv.value != self.power,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Decision {
    pub phase: Phase,
    pub command: Command,
    pub remaining: u64,
    pub attempt: u32,
}
impl Decision {
    fn new(phase: Phase, command: Command) -> Self {
        Self {
            phase,
            command,
            ..Self::default()
        }
    }
    fn missing(device: Device) -> Self {
        Self::new(Phase::Missing, Command::device(device))
    }
    fn wait(phase: Phase, command: Command, remaining: u64) -> Self {
        Self {
            remaining,
            ..Self::new(phase, command)
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    Entry,
    After,
    Guard,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Task {
    pub slot: u8,
    pub power: Power,
    pub optional: bool,
    pub group: u16,
    pub settle: u64,
}
impl Task {
    fn command(self) -> Command {
        Command {
            device: Device::Outlet,
            power: self.power,
            slot: self.slot,
            optional: self.optional,
            named_input: false,
            group: self.group,
            setting: None,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Observed {
    pub value: Power,
    pub time: Sample,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Readings<'a> {
    pub receiver: Observed,
    pub tv: Observed,
    pub input: &'a str,
    pub input_time: Sample,
    pub tv_port: &'a str,
    pub tv_time: Sample,
    pub target_input: &'a str,
    pub target_port: &'a str,
}
impl Readings<'_> {
    fn input_matches(&self) -> bool {
        self.input == self.target_input
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    // Unknown as a target means leave this device alone.
    pub receiver: Power,
    pub tv: Power,
    pub check_input: bool,
    pub check_port: bool,
    pub linked: bool,
    pub lead: u64,
    pub limits: Limits,
    pub settings: u32,
}

pub trait World {
    fn tasks(&self, stage: Stage) -> impl Iterator<Item = Task> + Clone;
    fn outlet(&self, slot: u8) -> Observed;
    fn seen(&self) -> Readings<'_>;
}

fn duration(p: Plan, w: &impl World) -> u64 {
    let receiver = p.receiver != Power::Unknown;
    let tv = p.tv != Power::Unknown;
    let mut steps = w.tasks(Stage::Entry).count() as u64
        + w.tasks(Stage::After).count() as u64
        + u64::from(p.settings)
        + u64::from(receiver)
        + u64::from(tv)
        + u64::from(p.check_input)
        + u64::from(p.check_port);
    let mut wait = 0;
    if (receiver || (tv && p.linked)) && w.tasks(Stage::Guard).next().is_some() {
        if p.receiver == Power::Off || (tv && p.linked) {
            wait = p.lead;
        }
        steps += w
            .tasks(Stage::Guard)
            .filter(|g| {
                !w.tasks(Stage::Entry)
                    .any(|e| e.slot == g.slot && e.power == Power::Off && !e.optional)
            })
            .count() as u64;
    }
    let settle = w.tasks(Stage::After).map(|t| t.settle).max().unwrap_or(0);
    wait.saturating_add(settle)
        .saturating_add(steps.saturating_mul(p.limits.duration()))
}

pub struct Sequence {
    plan: Option<Plan>,
    window: Window,
    selected: u64,
    entry: bool,
    primary: Budget<Command>,
    outlets: Outlets,
    sound: Sound,
    pub current: Decision,
}
impl Default for Sequence {
    // Standalone users may supply any u8 slot through World.
    fn default() -> Self {
        Self::for_outlets(PORTS)
    }
}

impl Sequence {
    /// For an installed layout, reserve only the slots it can address.
    /// A command outside this layout fails before authorizing any write.
    pub fn for_outlets(count: usize) -> Self {
        Self {
            plan: None,
            window: Window::default(),
            selected: 0,
            entry: false,
            primary: Budget::default(),
            outlets: Outlets::new(count),
            sound: Sound::default(),
            current: Decision::default(),
        }
    }

    pub fn start(&mut self, p: Plan, w: &impl World, now: u64) {
        self.window.start(now, duration(p, w), p.limits);
        self.plan = Some(p);
        self.selected = now;
        self.entry = true;
        self.primary = Budget::default();
        self.outlets.reset();
        self.sound = Sound::default();
        self.current = Decision::default();
    }
    pub fn cancel(&mut self) {
        self.window.cancel();
        self.plan = None;
        self.current = Decision::default();
    }
    pub fn active(&self) -> bool {
        self.plan.is_some()
    }

    pub fn assignment(&self, now: u64) -> Option<crate::assistant::Intent> {
        let cmd = self.current.command;
        if !self.active()
            || self.window.expired(now)
            || self.current.phase != Phase::Send
            || cmd.device != Device::Outlet
            || cmd.power == Power::Unknown
        {
            return None;
        }
        Some(crate::assistant::Intent::Set(
            cmd.slot.into(),
            cmd.power == Power::On,
        ))
    }

    fn switches(
        &self,
        w: &impl World,
        stage: Stage,
        now: u64,
        since: u64,
        check_input: bool,
    ) -> Decision {
        for task in w.tasks(stage) {
            let Some(skipped) = self.outlets.skipped(task.slot) else {
                return Decision::new(Phase::Failed, task.command());
            };
            if stage != Stage::Guard && skipped {
                continue;
            }
            let value = w.outlet(task.slot).value;
            let cmd = task.command();
            if value == task.power {
                continue;
            }
            if value == Power::Unknown {
                return Decision::new(Phase::Missing, cmd);
            }
            if task.settle != 0 {
                let due = since.saturating_add(task.settle);
                if now < due {
                    return Decision::wait(Phase::Settling, cmd, due - now);
                }
                let s = w.seen();
                if s.receiver.value != Power::On || !s.receiver.time.at_least(due) {
                    return Decision::missing(Device::Receiver);
                }
                if check_input && !s.input_time.at_least(due) {
                    return Decision::missing(Device::Input);
                }
            }
            return Decision::new(Phase::Send, cmd);
        }
        Decision::default()
    }

    fn guarded(&self, w: &impl World, now: u64, lead: u64, cmd: Command) -> Decision {
        let quiet = self.switches(w, Stage::Guard, now, 0, false);
        if quiet.phase != Phase::Ready {
            return quiet;
        }
        if lead != 0 {
            let guard = w.tasks(Stage::Guard).map(|t| (t, w.outlet(t.slot).time));
            match hold(guard, lead, now) {
                Gate::Wait(left) => return Decision::wait(Phase::Lead, cmd, left),
                Gate::Read(t) => return Decision::new(Phase::Missing, t.command()),
                Gate::Open => {}
            }
        }
        Decision::new(Phase::Send, cmd)
    }

    fn route(&self, p: Plan, w: &impl World, now: u64) -> Decision {
        let s = w.seen();
        let check_tv = p.linked && p.tv != Power::Unknown;
        let avr = if check_tv && !s.receiver.time.at_least(s.tv.time.stable) {
            Power::Unknown
        } else {
            s.receiver.value
        };
        let tv = s.tv.value;
        let change_tv = p.tv != Power::Unknown && tv != p.tv;
        let change_avr = p.receiver != Power::Unknown && avr != p.receiver;
        let linked = change_tv && check_tv;
        if avr == Power::Unknown && (change_avr || linked || p.check_input) {
            return Decision::missing(Device::Receiver);
        }
        if linked && tv == Power::Unknown {
            return Decision::missing(Device::Tv);
        }
        let first = change_avr && (p.receiver == Power::Off || !linked);
        if first || change_tv {
            if !first && tv == Power::Unknown {
                return Decision::missing(Device::Tv);
            }
            let cmd = if first {
                Command::power(Device::Receiver, p.receiver)
            } else {
                Command::power(Device::Tv, p.tv)
            };
            if first || linked {
                return self.guarded(w, now, if avr == Power::Off { 0 } else { p.lead }, cmd);
            }
            return Decision::new(Phase::Send, cmd);
        }
        if p.receiver == Power::Off {
            let quiet = self.switches(w, Stage::Guard, now, 0, false);
            if quiet.phase != Phase::Ready {
                return quiet;
            }
        }
        let since = if check_tv {
            s.receiver.time.stable.max(s.tv.time.stable)
        } else {
            s.receiver.time.stable
        };
        if p.check_input {
            if avr != Power::On {
                return Decision::missing(Device::Receiver);
            }
            if s.input.is_empty() || !s.input_time.at_least(since) {
                return Decision::missing(Device::Input);
            }
            if !s.input_matches() {
                return Decision::new(
                    Phase::Send,
                    Command {
                        named_input: true,
                        ..Command::device(Device::Input)
                    },
                );
            }
        }
        if p.check_port
            && (tv != Power::On
                || s.tv_time.stable < s.tv.time.stable
                || s.tv_port != s.target_port)
        {
            return Decision::missing(Device::TvInput);
        }
        self.switches(w, Stage::After, now, since, p.check_input)
    }

    fn equipment(&mut self, p: Plan, w: &impl World, now: u64) -> Decision {
        if self.entry {
            let entry = self.switches(w, Stage::Entry, now, 0, false);
            if entry.phase != Phase::Ready {
                return entry;
            }
            self.entry = false;
            self.outlets.new_stage();
        }
        self.route(p, w, now)
    }

    fn advance(
        &mut self,
        p: Plan,
        w: &impl World,
        now: u64,
        facts: &AudioFacts<'_>,
    ) -> (Decision, Branch) {
        self.window.begin_poll();
        let mut next = self.equipment(p, w, now);
        let mut setting = None;
        let mut branch = Branch::None;
        if next.phase == Phase::Ready && p.receiver == Power::On {
            let (audio, picked) =
                self.sound
                    .evaluate(now, self.selected, p.limits.interval(), &w.seen(), facts);
            branch = picked;
            match audio {
                Audio::Ready => {}
                Audio::Set(id) => {
                    setting = Some(id);
                    next = Decision::new(Phase::Send, Command::audio(id));
                }
                Audio::Missing => next = Decision::missing(Device::Audio),
                Audio::Observe(remaining) => {
                    return (
                        Decision::wait(Phase::Missing, Command::device(Device::Audio), remaining),
                        branch,
                    );
                }
                Audio::Failed => {
                    return (
                        Decision::new(Phase::Failed, Command::device(Device::Audio)),
                        branch,
                    );
                }
            }
        }
        if next.phase == Phase::Ready {
            return (next, branch);
        }
        (self.reconcile(p, w, now, setting, next), branch)
    }

    pub fn poll(
        &mut self,
        w: &impl World,
        now: u64,
        waiting: Command,
        facts: &AudioFacts<'_>,
    ) -> (Decision, Branch) {
        let Some(p) = self.plan else {
            return (self.current, Branch::None);
        };
        let (mut next, branch) = if waiting.device != Device::None {
            (self.wait(p, now, waiting), Branch::None)
        } else {
            self.advance(p, w, now, facts)
        };
        // A final matching observation wins at the deadline, but a new write cannot.
        if !matches!(next.phase, Phase::Ready | Phase::Failed) && self.window.expired(now) {
            next = Decision {
                phase: Phase::Failed,
                ..Decision::default()
            };
        }
        if matches!(next.phase, Phase::Ready | Phase::Failed) {
            self.cancel();
        }
        self.current = next;
        (next, branch)
    }
}
