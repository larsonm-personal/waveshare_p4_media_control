//! Live completed gestures. Transport, presentation and source identity are host concerns.
pub mod session;
use confirmed_volume::{Batch, Dial, Limits, TIMEOUT_MS};
pub use confirmed_volume::{Command, Level};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Turn(i32),
    /// A relative change from the first dark-screen detent. If the worker
    /// is busy, its time in the queue comes out of the same wake budget.
    WakeTurn {
        steps: i32,
        at: u64,
    },
    ToggleMute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Sent,
    Read,
    Blocked,
    Uncertain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    LimitMissing,
    Unavailable,
    Limit,
    Blocked,
    Uncertain,
    Source,
    Expired,
    Unchanged,
    External,
    Busy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    None,
    Write(Command),
    /// Zero requests fresh state before applying a wake turn. Positive
    /// attempts are readbacks after a write.
    Read(u8),
    Confirmed,
    Stop(Stop),
}

#[derive(Debug, Clone, Copy)]
pub struct Reading {
    pub level: Level,
    pub source: u64,
    pub started: u64,
}

#[derive(Debug, Clone, Copy)]
struct Pending {
    dial: Dial,
    command: Option<Command>,
    initial: Reading,
    ceiling: i32,
    issued: u64,
    retries: u8,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Control {
    pending: Option<Pending>,
}

impl Control {
    pub fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    pub fn deadline(&self) -> Option<u64> {
        let p = self.pending.as_ref()?;
        Some(p.dial.deadline()?.min(p.issued.saturating_add(TIMEOUT_MS)))
    }

    pub fn initial(&self) -> Option<(Level, Command)> {
        let p = self.pending.as_ref()?;
        Some((p.initial.level, p.command?))
    }

    pub fn request(
        &mut self,
        input: Input,
        shown: Option<Reading>,
        limit: Option<i32>,
        now: u64,
    ) -> Decision {
        if self.waiting() {
            return Decision::Stop(Stop::Busy);
        }
        let Some(ceiling) = limit else {
            return Decision::Stop(Stop::LimitMissing);
        };
        let Some(initial) = shown else {
            return Decision::Stop(Stop::Unavailable);
        };
        let Some(mut dial) = Dial::new(Limits {
            floor: -160,
            ceiling,
            step: 1,
        }) else {
            return Decision::Stop(Stop::Limit);
        };
        dial.observe(initial.level, initial.started, now);
        let mut pending = Pending {
            dial,
            command: None,
            initial,
            ceiling,
            issued: now,
            retries: 0,
        };
        match input {
            Input::WakeTurn { steps, at } => {
                if at > now || now - at >= TIMEOUT_MS {
                    return Decision::Stop(Stop::Expired);
                }
                if !pending.dial.wake_turn(steps, at) {
                    return Decision::Stop(Stop::Unavailable);
                }
                pending.issued = at;
                self.pending = Some(pending);
                return Decision::Read(0);
            }
            Input::Turn(steps) => pending.dial.turn(steps, now),
            Input::ToggleMute => pending.dial.set_muted(!initial.level.muted, now),
        };
        self.write(pending, now)
    }

    fn write(&mut self, mut pending: Pending, now: u64) -> Decision {
        let Some(command) = pending.dial.next(now, Batch::Complete) else {
            return Decision::Stop(Stop::Limit);
        };
        pending.command = Some(command);
        self.pending = Some(pending);
        Decision::Write(command)
    }

    pub fn finish(
        &mut self,
        delivery: Delivery,
        reading: Option<Reading>,
        limit: Option<i32>,
        now: u64,
    ) -> Decision {
        let Some(mut p) = self.pending.take() else {
            return Decision::None;
        };
        match delivery {
            Delivery::Blocked => return Decision::Stop(Stop::Blocked),
            Delivery::Uncertain => return Decision::Stop(Stop::Uncertain),
            Delivery::Sent | Delivery::Read => {}
        }
        let Some(read) = reading else {
            return Decision::Stop(Stop::Source);
        };
        if read.source != p.initial.source || limit != Some(p.ceiling) {
            return Decision::Stop(Stop::Source);
        }
        if now < p.issued || now - p.issued >= TIMEOUT_MS {
            return Decision::Stop(Stop::Expired);
        }
        let target = p.dial.target();
        if p.command.is_none() && delivery == Delivery::Read {
            // The session matched the worker's reply to this wake request.
            p.dial.observe_wake_reply(read.level, read.started, now);
        } else {
            p.dial.observe(read.level, read.started, now);
        }
        if p.dial.confirmed().is_none() {
            return Decision::Stop(Stop::Expired);
        }
        if p.command.is_none() {
            // Preserve the detent's deadline. The worker still checks this
            // new level and source immediately before the single write.
            p.initial = read;
            return self.write(p, now);
        }
        if p.dial.waiting() {
            if p.retries == 2 {
                return Decision::Stop(Stop::Unchanged);
            }
            p.retries += 1;
            self.pending = Some(p);
            return Decision::Read(p.retries);
        }
        if Some(read.level) != target {
            return Decision::Stop(Stop::External);
        }
        Decision::Confirmed
    }
}
