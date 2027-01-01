//! One selected scene per session. The host borrows the installed target
//! by (revision, row), and keeps device names and actual sends in the product layer.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Status {
    #[default]
    Following,
    Pending,
    Confirmed,
    Blocked,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Reason {
    #[default]
    None,
    Timeout,
    Unlinked,
    Unavailable,
    Refused,
    Disconnected,
    Changed,
    Guard,
    Interlock,
    NotSent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receipt {
    Sent,
    Uncertain,
    Unchanged,
    Interlock(u8),
    Refused,
    NotSent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub row: u32,
    pub revision: u32,
    pub shutdown: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Links<'a> {
    pub receiver: bool,
    pub television: bool,
    pub tv_power: bool,
    pub occupied: bool,
    pub switches: &'a [u8],
}

impl Links<'_> {
    fn missing(self, task: OutletCommand) -> bool {
        !task.optional && self.switches.get(usize::from(task.slot)) != Some(&1)
    }

    fn problem(self, plan: Plan, world: &impl World) -> Option<(Reason, Command)> {
        let tv = world.seen().tv.value;
        if (plan.receiver != Power::Unknown || plan.check_input) && !self.receiver {
            return Some((Reason::Unlinked, Command::Observe(Device::Receiver)));
        }
        if (plan.tv != Power::Unknown || plan.check_port) && !self.television {
            return Some((Reason::Unlinked, Command::Observe(Device::Tv)));
        }
        if !self.tv_power && plan.tv != Power::Unknown && tv != Power::Unknown && plan.tv != tv {
            return Some((Reason::Unavailable, Command::Observe(Device::Tv)));
        }
        // Check every required entry before making any changes. A power
        // guard is conditional and gets checked only if it is actually used.
        world
            .tasks(Stage::Entry)
            .chain(world.tasks(Stage::After))
            .find(|&task| self.missing(task.outlet))
            .map(|task| (Reason::Unlinked, task.command()))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub selection: Selection,
    pub run: u64,
    pub ticket: u64,
    pub wake: u64,
    pub deadline: u64,
    /// Absolute so repeated observations and page changes cannot renew it.
    pub notice_until: u64,
    pub status: Status,
    pub reason: Reason,
    pub observed: Power,
    pub offline: bool,
}

/// Derived once with the decision. Reading this summary must not advance
/// a wait or authorize another poll, write or retry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Display {
    pub retry_off: bool,
    pub waiting: bool,
    pub tv_input: bool,
}

impl Progress {
    pub fn display(self, current: Decision) -> Display {
        let pending = self.status == Status::Pending;
        let blocked = self.status == Status::Blocked;
        Display {
            retry_off: blocked && self.selection.shutdown,
            waiting: pending && matches!(current.phase, Phase::Lead | Phase::Settling),
            tv_input: current.command.device() == Device::TvInput && (pending || blocked),
        }
    }
}

#[derive(Clone, Copy)]
struct Dispatch {
    command: Command,
    at: u64,
    inherited: bool,
    occupied: bool,
}

// An outlet check uses the normal missing-read budget. Treating the
// completed transport as busy would bypass optional-role retirement and
// stop the whole scene. Preserve a cached mismatch for the retry gate.
struct Feedback<'a, W> {
    world: &'a W,
    stale: Option<OutletCommand>,
}
impl<W: World> World for Feedback<'_, W> {
    fn tasks(&self, stage: Stage) -> impl Iterator<Item = Task> + Clone {
        self.world.tasks(stage)
    }
    fn outlet(&self, slot: u8) -> Observed {
        let reading = self.world.outlet(slot);
        if self
            .stale
            .is_some_and(|cmd| cmd.slot == slot && Power::from(cmd.on) == reading.value)
        {
            Observed::default()
        } else {
            reading
        }
    }
    fn seen(&self) -> Readings<'_> {
        self.world.seen()
    }
}

impl Dispatch {
    // The timestamp belongs to the start of a read. A receipt or a later
    // delivery of an old match cannot prove that a command took effect.
    fn outstanding(self, world: &impl World, facts: &AudioFacts<'_>) -> bool {
        let s = world.seen();
        let later = |sample: Sample| sample.started.is_some_and(|at| at > self.at);
        match self.command {
            Command::Outlet(outlet) => !later(world.outlet(outlet.slot).time),
            Command::Receiver { .. } => !later(s.receiver.time),
            Command::Tv { .. } => !later(s.tv.time),
            Command::SelectInput => !later(s.input_time),
            Command::Audio(setting) => {
                !later(s.input_time)
                    || !facts.source_current
                    || !facts
                        .choices
                        .iter()
                        .any(|item| item.setting == setting && item.matched.is_some())
            }
            Command::None | Command::Observe(_) => false,
        }
    }
}

#[derive(Default)]
pub struct Lifecycle {
    sequence: Sequence,
    progress: Progress,
    next_ticket: u64,
    checking: Option<Dispatch>,
}

/// The first decision for a new selection. It has no run, ticket or
/// reservation, and cannot be submitted to a worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inspection {
    pub next: Decision,
    pub reason: Reason,
    pub prior: bool,
}

impl Lifecycle {
    /// Allocate retry state when the role list is installed, before input.
    pub fn for_outlets(count: usize) -> Self {
        Self {
            sequence: Sequence::for_outlets(count),
            progress: Progress::default(),
            next_ticket: 0,
            checking: None,
        }
    }

    /// Drop the previous selection and any pending release checks while
    /// retaining the run and ticket counters across a settings change.
    pub fn install_outlets(&mut self, count: usize) {
        self.clear();
        if self.sequence.outlets.len() != count.min(PORTS) {
            self.sequence = Sequence::for_outlets(count);
        }
    }

    pub fn progress(&self) -> Progress {
        self.progress
    }

    pub fn current(&self) -> Decision {
        self.sequence.current
    }

    /// An optional switch can be skipped independently on both sides
    /// of the route change. Guards are required and never get skipped.
    pub fn skipped_outlet(&self) -> Option<(Stage, OutletCommand)> {
        let action = self.current();
        if action.phase != Phase::Skipped {
            return None;
        }
        let stage = if self.sequence.entry {
            Stage::Entry
        } else {
            Stage::After
        };
        Some((stage, action.command.outlet()?))
    }

    pub fn pending(&self) -> bool {
        self.progress.status == Status::Pending
    }

    /// A receipt alone cannot certify a state change.
    pub fn verifying(&self) -> bool {
        self.checking.is_some()
    }

    pub fn assignment(&self, now: u64) -> Option<crate::assistant::Intent> {
        (self.progress.ticket != 0)
            .then(|| self.sequence.assignment(now))
            .flatten()
    }

    /// A zero row is a raw, anonymous planner invocation. Named selections
    /// are stable for one installed revision, including repeated taps.
    pub fn select(
        &mut self,
        key: Selection,
        retry: bool,
        plan: Plan,
        world: &impl World,
        now: u64,
    ) -> Option<u64> {
        let old = self.progress;
        if old.offline
            || (retry && (old.status != Status::Blocked || key != old.selection))
            || (self.pending() && key.row != 0 && key == old.selection)
        {
            return Some(old.run);
        }
        let run = old.run.checked_add(1)?;
        self.checking = self.inherited(now);
        self.sequence.start(plan, world, now);
        self.progress = Progress {
            selection: key,
            run,
            status: Status::Pending,
            deadline: self.sequence.window.deadline().unwrap_or(now),
            wake: now,
            ..Progress::default()
        };
        Some(run)
    }

    pub fn clear(&mut self) {
        self.sequence.cancel();
        self.checking = None;
        self.progress = Progress {
            run: self.progress.run,
            offline: self.progress.offline,
            ..Progress::default()
        };
    }

    // An old job can already be in a worker when the user changes
    // scenes. Preserve its observation barrier independently of the
    // selection. The old run can never deliver a receipt to the new one.
    fn inherited(&self, now: u64) -> Option<Dispatch> {
        let mut old = if self.progress.ticket != 0 && self.progress.selection.row != 0 {
            Dispatch {
                command: self.current().command,
                at: now,
                inherited: true,
                occupied: false,
            }
        } else {
            self.checking?
        };
        if matches!(old.command, Command::Audio(_)) || (!self.pending() && !old.inherited) {
            return None;
        }
        old.inherited = true;
        Some(old)
    }

    pub fn cancel(&mut self, now: u64) {
        if self.pending() {
            let previous = self.inherited(now);
            self.clear();
            self.checking = previous;
        }
    }

    pub fn connect(&mut self, online: bool) {
        if self.progress.offline == online {
            self.clear();
            self.progress.offline = !online;
        }
    }

    pub fn disconnected(&mut self) {
        if self.pending() {
            self.stop(Reason::Disconnected, Command::default());
        }
    }

    fn stop(&mut self, reason: Reason, command: Command) {
        self.sequence.cancel();
        self.sequence.current = Decision::new(Phase::Failed, command);
        self.progress.status = Status::Blocked;
        self.progress.reason = reason;
        self.progress.ticket = 0;
        self.progress.wake = 0;
        self.progress.notice_until = 0;
        self.checking = None;
    }

    pub fn receipt(&mut self, ticket: u64, delivery: Receipt, now: u64) -> bool {
        if ticket == 0 || ticket != self.progress.ticket || !self.pending() {
            return false;
        }
        self.progress.ticket = 0;
        let command = self.current().command;
        match delivery {
            Receipt::Sent | Receipt::Uncertain => {
                self.checking = Some(Dispatch {
                    command,
                    at: now,
                    inherited: false,
                    occupied: false,
                });
            }
            Receipt::Interlock(slot) => self.stop(
                Reason::Interlock,
                Command::Outlet(OutletCommand::new(slot, false)),
            ),
            Receipt::NotSent => self.stop(Reason::NotSent, command),
            Receipt::Refused => self.stop(Reason::Refused, command),
            Receipt::Unchanged => {}
        }
        true
    }

    /// Evaluate the same interlocks and observation barrier as a replacement.
    /// Use a private set of retry counters. Never advance the running window.
    pub fn inspect(
        &self,
        plan: Plan,
        world: &impl World,
        now: u64,
        audio: &AudioFacts<'_>,
        links: Links<'_>,
    ) -> Inspection {
        if self.progress.offline {
            return Inspection {
                next: Decision::new(Phase::Failed, Command::None),
                reason: Reason::Disconnected,
                prior: false,
            };
        }
        let mut probe = Self::for_outlets(self.sequence.outlets.len());
        probe.checking = self.inherited(now);
        probe.sequence.start(plan, world, now);
        probe.decide(world, now, Command::None, audio, Some(links));
        Inspection {
            next: probe.current(),
            reason: probe.progress.reason,
            prior: probe.checking.is_some(),
        }
    }

    fn decide(
        &mut self,
        world: &impl World,
        now: u64,
        waiting: Command,
        audio: &AudioFacts<'_>,
        links: Option<Links<'_>>,
    ) -> Option<Branch> {
        let plan = self.sequence.plan?;
        if let Some((reason, cmd)) = links.and_then(|v| v.problem(plan, world)) {
            self.stop(reason, cmd);
            return Some(Branch::None);
        }
        if let Some(d) = self.checking.as_mut().filter(|d| d.inherited) {
            let occupied = links.is_some_and(|v| v.occupied);
            if occupied || d.occupied {
                d.at = now;
            }
            d.occupied = occupied;
        }
        let checking = self
            .checking
            .filter(|d| d.occupied || d.outstanding(world, audio));
        self.checking = checking;
        let stale = checking
            .filter(|d| !d.inherited)
            .and_then(|d| d.command.outlet());
        let busy = if waiting == Command::None && stale.is_none() {
            checking.map_or(waiting, |d| d.command)
        } else {
            waiting
        };
        let evidence = Feedback { world, stale };
        let (decision, branch) = self.sequence.poll(&evidence, now, busy, audio);
        if decision.phase == Phase::Skipped {
            self.checking = None;
        }
        let cmd = decision.command;
        if let Command::Outlet(outlet) = cmd
            && links.is_some_and(|l| l.missing(outlet))
        {
            self.stop(Reason::Unlinked, cmd);
            return Some(branch);
        }
        Some(branch)
    }

    pub fn poll(
        &mut self,
        world: &impl World,
        now: u64,
        waiting: Command,
        audio: &AudioFacts<'_>,
        links: Option<Links<'_>>,
    ) -> Option<Branch> {
        let plan = self.sequence.plan?;
        let branch = self.decide(world, now, waiting, audio, links)?;
        if self.progress.status == Status::Blocked {
            return Some(branch);
        }
        let decision = self.current();
        let progress = &mut self.progress;
        progress.ticket = 0;
        progress.wake = 0;
        match decision.phase {
            Phase::Failed => {
                progress.status = Status::Blocked;
                progress.reason = Reason::Timeout;
            }
            Phase::Ready => {
                progress.status = Status::Confirmed;
                progress.notice_until = now.saturating_add(2_200);
            }
            phase => {
                if phase == Phase::Send {
                    self.next_ticket = self.next_ticket.checked_add(1)?;
                    progress.ticket = self.next_ticket;
                }
                progress.deadline = self.sequence.window.deadline().unwrap_or(now);
                let interval = (plan.limits.interval() / 2).clamp(1, 500);
                let delay = if decision.remaining == 0 {
                    interval
                } else {
                    interval.min(decision.remaining)
                };
                progress.wake = now.saturating_add(delay).min(progress.deadline);
            }
        }
        Some(branch)
    }

    /// A manual override retires the check mark. A protected outlet that
    /// wakes after shutdown needs an explicit retry. Neither path can write.
    pub fn observe(&mut self, plan: Plan, world: &impl World, now: u64) {
        if self.progress.status != Status::Confirmed {
            return;
        }
        let seen = world.seen();
        let comparison = compare(plan, &seen, &AudioFacts::default(), now);
        let (device, observed) =
            if plan.receiver != Power::Unknown && plan.receiver != seen.receiver.value {
                (Device::Receiver, seen.receiver.value)
            } else if plan.check_input && !comparison.input_matches {
                (Device::Input, Power::Unknown)
            } else if plan.check_port && !comparison.port_matches {
                (Device::TvInput, Power::Unknown)
            } else if plan.tv != Power::Unknown && plan.tv != seen.tv.value {
                (Device::Tv, seen.tv.value)
            } else {
                if self.progress.selection.shutdown
                    && let Some(task) = world
                        .tasks(Stage::Guard)
                        .find(|g| world.outlet(g.outlet.slot).value != Power::Off)
                {
                    self.stop(Reason::Guard, task.command());
                    self.progress.observed = world.outlet(task.outlet.slot).value;
                }
                return;
            };
        self.clear();
        self.progress.reason = Reason::Changed;
        self.progress.observed = observed;
        self.sequence.current.command = Command::Observe(device);
    }
}
