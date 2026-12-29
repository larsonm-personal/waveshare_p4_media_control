//! Product ordering on top of the reusable guard and retry primitives.
//! Resolved targets are borrowed by revision. No labels or transport handles
//! live in the runner, and a poll can produce at most one write.
use guarded_sequence::{Budget, Gate, Next, Wait, Window, hold};
pub use guarded_sequence::{Limits, Sample};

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
    pub setting: u16,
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
    fn audio(setting: u16) -> Self {
        Self {
            setting,
            ..Self::device(Device::Audio)
        }
    }
    fn unresolved(self, seen: &Readings<'_>, audio: u16) -> bool {
        match self.device {
            Device::Input => {
                self.named_input && (seen.receiver.value != Power::On || !seen.input_matches())
            }
            Device::Audio => audio == 0 || self.setting == audio,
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
            setting: 0,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Observed {
    pub value: Power,
    pub time: Sample,
}
#[derive(Clone, Copy, Debug)]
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

// A codec alternative is selected once the route is confirmed. The native
// adapter describes the chosen branch only after this poll commits it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum Branch {
    #[default]
    None,
    Then,
    Else,
    Skip,
    Fail,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Audio {
    #[default]
    Ready,
    Missing,
    Set(u16),
    Observe(u64),
    Failed,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Choice {
    pub setting: u16,
    pub matched: Option<bool>,
    pub branch: Branch,
}

#[derive(Debug, Default)]
pub struct AudioFacts<'a> {
    pub source_current: bool,
    pub rule: Option<Rule<'a>>,
    pub choices: &'a [Choice],
    // An optional pre-resolved setting is also useful to offline consumers.
    pub selected: u16,
}
#[derive(Debug, Clone, Copy)]
pub struct Rule<'a> {
    pub expected: &'a str,
    pub observed: &'a str,
    pub stamp: Sample,
    pub skip_unknown: bool,
}

fn codec(bytes: &str) -> impl Iterator<Item = u8> + '_ {
    // ASCII case and runs of spaces only. Preserve the '+' in DD+.
    let mut previous_space = false;
    bytes.trim_matches(' ').bytes().filter_map(move |x| {
        let duplicate = x == b' ' && previous_space;
        previous_space = x == b' ';
        (!duplicate).then_some(x.to_ascii_uppercase())
    })
}

impl Rule<'_> {
    // Both execution and preview reject a codec from a previous route.
    // Execution alone owns the observation window and its expiry policy.
    fn choice(self, now: u64, selected: u64, seen: &Readings<'_>, current: bool) -> Option<Branch> {
        let since = selected
            .max(seen.receiver.time.stable)
            .max(seen.input_time.stable);
        if !current
            || !seen.input_time.at_least(selected)
            || !self.stamp.at_least(since)
            || !self.stamp.fresh(now, MAX_AGE)
            || self.observed.trim_matches(' ').is_empty()
        {
            return None;
        }
        Some(if codec(self.observed).eq(codec(self.expected)) {
            Branch::Then
        } else {
            Branch::Else
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comparison {
    pub guard: bool,
    pub input_current: bool,
    pub input_matches: bool,
    pub port_matches: bool,
    pub audio_current: bool,
    pub branch: Branch,
}

/// Evaluate a single observation. This cannot select a target, advance an
/// active deadline, consume a pending acknowledgement or generate a request.
pub fn compare(plan: Plan, seen: &Readings<'_>, facts: &AudioFacts<'_>, now: u64) -> Comparison {
    let changes = |goal, actual| goal != Power::Unknown && goal != actual;
    let guard = changes(plan.receiver, seen.receiver.value)
        || (plan.linked && changes(plan.tv, seen.tv.value));
    let input_current = seen.receiver.value == Power::On
        && seen.input_time.at_least(seen.receiver.time.stable)
        && seen.input_time.fresh(now, MAX_AGE)
        && !seen.input.is_empty();
    let input_matches = input_current && seen.input_matches();
    let port_matches = seen.tv.value == Power::On
        && seen.tv_time.stable >= seen.tv.time.stable
        && seen.tv_time.fresh(now, MAX_AGE)
        && seen.tv_port == seen.target_port;
    let audio_current = facts.source_current
        && input_current
        && (!plan.check_input || input_matches)
        && (!plan.check_port || port_matches);
    let branch = facts
        .rule
        .and_then(|r| r.choice(now, 0, seen, audio_current))
        .unwrap_or(Branch::None);
    Comparison {
        guard,
        input_current,
        input_matches,
        port_matches,
        audio_current,
        branch,
    }
}

#[derive(Default)]
struct Sound {
    window: Option<u64>,
    chosen: Branch,
}
impl Sound {
    fn evaluate(
        &mut self,
        now: u64,
        selected: u64,
        timeout: u64,
        seen: &Readings<'_>,
        facts: &AudioFacts<'_>,
    ) -> (Audio, Branch) {
        if facts.selected != 0 {
            return (Audio::Set(facts.selected), Branch::None);
        }
        let mut action = Branch::None;
        if let Some(rule) = facts.rule.filter(|_| self.chosen == Branch::None) {
            let deadline = *self
                .window
                .get_or_insert_with(|| now.saturating_add(timeout));
            let choice = rule.choice(now, selected, seen, now <= deadline && facts.source_current);
            if choice.is_none() && now < deadline {
                return (Audio::Observe(deadline - now), Branch::None);
            }
            self.chosen = if let Some(branch) = choice {
                branch
            } else if rule.skip_unknown {
                Branch::Skip
            } else {
                Branch::Fail
            };
            action = self.chosen;
            if action == Branch::Fail {
                return (Audio::Failed, action);
            }
        }
        for option in facts.choices {
            if option.branch != Branch::None && option.branch != self.chosen {
                continue;
            }
            if !facts.source_current {
                return (Audio::Missing, action);
            }
            if option.matched == Some(false) {
                return (Audio::Set(option.setting), action);
            }
        }
        (Audio::Ready, action)
    }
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
    outlets: [Budget<Power>; PORTS],
    skipped: [bool; PORTS],
    active_ports: usize,
    sound: Sound,
    pub current: Decision,
}
impl Default for Sequence {
    fn default() -> Self {
        Self {
            plan: None,
            window: Window::default(),
            selected: 0,
            entry: false,
            primary: Budget::default(),
            outlets: [Budget::default(); PORTS],
            skipped: [false; PORTS],
            active_ports: 0,
            sound: Sound::default(),
            current: Decision::default(),
        }
    }
}
impl Sequence {
    pub fn start(&mut self, p: Plan, w: &impl World, now: u64) {
        self.window.start(now, duration(p, w), p.limits);
        self.plan = Some(p);
        self.selected = now;
        self.entry = true;
        self.primary = Budget::default();
        self.outlets[..self.active_ports].fill(Budget::default());
        self.skipped.fill(false);
        self.active_ports = 0;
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
            let port = usize::from(task.slot);
            if stage != Stage::Guard && self.skipped[port] {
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
            self.skipped.fill(false);
        }
        self.route(p, w, now)
    }

    fn wait(&mut self, p: Plan, now: u64, cmd: Command) -> Decision {
        let wait = if cmd.device == Device::Outlet {
            let index = usize::from(cmd.slot);
            self.active_ports = self.active_ports.max(index + 1);
            self.window.wait(&mut self.outlets[index], now, p.limits)
        } else {
            self.window.wait(&mut self.primary, now, p.limits)
        };
        match wait {
            Wait::Until {
                remaining,
                attempt,
                inherited,
            } => Decision {
                phase: if inherited {
                    Phase::Finishing
                } else {
                    Phase::Confirming
                },
                command: cmd,
                remaining,
                attempt,
            },
            Wait::Failed(attempt) => Decision {
                phase: Phase::Failed,
                command: cmd,
                remaining: 0,
                attempt,
            },
            Wait::Done => Decision::default(),
        }
    }

    fn reconcile(
        &mut self,
        p: Plan,
        w: &impl World,
        now: u64,
        audio: u16,
        mut next: Decision,
    ) -> Decision {
        let cmd = next.command;
        let seen = w.seen();
        for (i, lane) in self.outlets[..self.active_ports].iter_mut().enumerate() {
            if cmd.device == Device::Outlet
                && i == usize::from(cmd.slot)
                && next.phase == Phase::Missing
            {
                continue;
            }
            if lane
                .key()
                .is_some_and(|power| w.outlet(i as u8).value == power)
            {
                *lane = Budget::default();
            }
        }
        if self.primary.sent()
            && self
                .primary
                .key()
                .is_some_and(|prev| !prev.unresolved(&seen, audio))
        {
            self.primary = Budget::default();
        }
        if !matches!(next.phase, Phase::Send | Phase::Missing) {
            return next;
        }
        let write = next.phase == Phase::Send;
        let result = if cmd.device == Device::Outlet {
            let index = usize::from(cmd.slot);
            self.active_ports = self.active_ports.max(index + 1);
            let lane = &mut self.outlets[index];
            let status = lane.advance(
                cmd.power,
                lane.key() == Some(cmd.power),
                write,
                Some(w.outlet(cmd.slot).time),
                now,
                p.limits,
            );
            next.attempt = lane.attempt();
            if status == Next::Exhausted && cmd.optional {
                self.skipped[index] = true;
                *lane = Budget::default();
                self.window.extend(p.limits.interval());
                next.phase = Phase::Skipped;
                return next;
            }
            status
        } else {
            let same = self.primary.key().is_some_and(|old| {
                (cmd.device == old.device && cmd.setting == old.setting)
                    || (!write && old.unresolved(&seen, audio))
            });
            let retry =
                matches!(cmd.device, Device::Input | Device::Audio).then_some(seen.input_time);
            let status = self.primary.advance(cmd, same, write, retry, now, p.limits);
            next.attempt = self.primary.attempt();
            if status == Next::Exhausted {
                next.command = self.primary.key().unwrap_or(cmd);
            }
            status
        };
        next.phase = match result {
            Next::Write => Phase::Send,
            Next::Read => Phase::Missing,
            Next::Confirm => Phase::Confirming,
            Next::Exhausted => Phase::Failed,
        };
        next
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
        let mut setting = 0;
        let mut branch = Branch::None;
        if next.phase == Phase::Ready && p.receiver == Power::On {
            let (audio, picked) =
                self.sound
                    .evaluate(now, self.selected, p.limits.interval(), &w.seen(), facts);
            branch = picked;
            match audio {
                Audio::Ready => {}
                Audio::Set(id) => {
                    setting = id;
                    next = Decision::new(Phase::Send, Command::audio(id));
                }
                Audio::Missing => next = Decision::missing(Device::Audio),
                Audio::Observe(remaining) => {
                    return (
                        Decision::wait(Phase::Missing, Command::audio(u16::MAX), remaining),
                        branch,
                    );
                }
                Audio::Failed => {
                    return (
                        Decision::new(Phase::Failed, Command::audio(u16::MAX)),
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

#[cfg(test)]
mod comparison_tests {
    use super::*;
    #[test]
    fn comparison_does_not_infer_an_audio_match_from_a_previous_input() {
        let plan = Plan {
            receiver: Power::On,
            tv: Power::Off,
            check_input: true,
            check_port: false,
            linked: true,
            lead: 2000,
            limits: Limits::new(500, 2).unwrap(),
            settings: 1,
        };
        let stamp = Sample {
            started: Some(45),
            stable: 40,
        };
        let on = Observed {
            value: Power::On,
            time: stamp,
        };
        let mut seen = Readings {
            receiver: on,
            tv: on,
            input: "GAME",
            input_time: stamp,
            tv_port: "",
            tv_time: stamp,
            target_input: "GAME",
            target_port: "HDMI2",
        };
        let mut facts = AudioFacts {
            source_current: true,
            rule: Some(Rule {
                expected: "DD+ Surround",
                observed: " dd+   SURROUND ",
                stamp,
                skip_unknown: false,
            }),
            ..Default::default()
        };
        let initial = compare(plan, &seen, &facts, 60);
        assert!(initial.guard && initial.input_matches && initial.audio_current);
        assert_eq!(initial.branch, Branch::Then);
        facts.rule.as_mut().unwrap().observed = "DD Surround";
        assert_eq!(compare(plan, &seen, &facts, 60).branch, Branch::Else);
        facts.rule.as_mut().unwrap().stamp.started = Some(39);
        assert_eq!(compare(plan, &seen, &facts, 60).branch, Branch::None);
        facts.rule.as_mut().unwrap().stamp = stamp;
        assert!(
            !compare(
                Plan {
                    check_port: true,
                    ..plan
                },
                &seen,
                &facts,
                60
            )
            .audio_current
        );
        seen.input = "CD";
        assert!(!compare(plan, &seen, &facts, 60).audio_current);
        seen.input = "GAME";
        let expired = compare(plan, &seen, &facts, 45 + MAX_AGE);
        assert!(!expired.input_current && !expired.audio_current);
        assert_eq!(expired.branch, Branch::None);
    }
}
