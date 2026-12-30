//! Live completed gestures. Transport, presentation and source identity are host concerns.
pub mod session;
use confirmed_volume::{Batch, Dial, Limits, TIMEOUT_MS};
pub use confirmed_volume::{Command, Level};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Turn(i32),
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
    command: Command,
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
        self.pending.as_ref()?.dial.deadline()
    }

    pub fn initial(&self) -> Option<(Level, Command)> {
        let p = self.pending.as_ref()?;
        Some((p.initial.level, p.command))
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
        match input {
            Input::Turn(steps) => dial.turn(steps, now),
            Input::ToggleMute => dial.set_muted(!initial.level.muted, now),
        };
        let Some(command) = dial.next(now, Batch::Complete) else {
            return Decision::Stop(Stop::Limit);
        };
        self.pending = Some(Pending {
            dial,
            command,
            initial,
            ceiling,
            issued: now,
            retries: 0,
        });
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
        p.dial.observe(read.level, read.started, now);
        if p.dial.confirmed().is_none() {
            return Decision::Stop(Stop::Expired);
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
