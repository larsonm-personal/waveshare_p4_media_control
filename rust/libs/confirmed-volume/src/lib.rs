//! Deterministic, single-owner volume and mute decisions.
//! All times are monotonic milliseconds. Levels and steps are integer half-dB.
#![no_std]
#![forbid(unsafe_code)]

pub const BATCH_MS: u64 = 75;
pub const TIMEOUT_MS: u64 = 1200;
pub const STALE_MS: u64 = 3000;
pub const MAX_CHANGE: i32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub half_db: i32,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Volume(i32),
    Mute(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Batch {
    Collecting,
    Complete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub floor: i32,
    pub ceiling: i32,
    pub step: i32,
}

#[derive(Debug, Clone, Copy)]
struct Active {
    confirmed: Level,
    target: Level,
    sent: Option<(Level, u64)>,
    sampled: u64,
    started: u64,
}

impl Active {
    fn pending(&self) -> bool {
        self.sent.is_some() || self.target != self.confirmed
    }

    fn fresh(&self, now: u64) -> bool {
        within(now, self.sampled, STALE_MS)
            && self.sent.is_none_or(|(_, at)| within(now, at, TIMEOUT_MS))
    }
}

fn within(now: u64, start: u64, duration: u64) -> bool {
    now.checked_sub(start).is_some_and(|age| age < duration)
}

#[derive(Debug, Clone, Copy)]
enum State {
    Empty,
    Wake { at: u64, delta: i32 },
    Ready(Active),
}

#[derive(Debug, Clone, Copy)]
pub struct Dial {
    limits: Limits,
    state: State,
    ignore_through: Option<u64>,
}

impl Dial {
    /// A missing or invalid limit never enables commands.
    pub fn new(limits: Limits) -> Option<Self> {
        (limits.floor < limits.ceiling && (1..=MAX_CHANGE).contains(&limits.step)).then_some(Self {
            limits,
            state: State::Empty,
            ignore_through: None,
        })
    }

    /// Disconnect, standby, change of source or incomplete reading.
    pub fn reset(&mut self, now: u64) {
        self.state = State::Empty;
        self.ignore_through = Some(now);
    }

    fn active(&self) -> Option<&Active> {
        match &self.state {
            State::Ready(a) => Some(a),
            _ => None,
        }
    }

    pub fn confirmed(&self) -> Option<Level> {
        Some(self.active()?.confirmed)
    }

    pub fn target(&self) -> Option<Level> {
        Some(self.active()?.target)
    }

    pub fn waiting(&self) -> bool {
        self.active().is_some_and(|a| a.sent.is_some())
    }

    pub fn wake_delta(&self) -> Option<i32> {
        match self.state {
            State::Wake { delta, .. } => Some(delta),
            _ => None,
        }
    }

    pub fn pending(&self) -> bool {
        self.wake_delta().is_some() || self.active().is_some_and(Active::pending)
    }

    /// The host must also call next on input or completion.
    pub fn deadline(&self) -> Option<u64> {
        match self.state {
            State::Empty => None,
            State::Wake { at, .. } => Some(at.saturating_add(TIMEOUT_MS)),
            State::Ready(a) => {
                let expiry = a.sampled.saturating_add(STALE_MS);
                match a.sent {
                    Some((_, at)) => Some(expiry.min(at.saturating_add(TIMEOUT_MS))),
                    None if a.target != a.confirmed => {
                        let due = if a.target.muted && !a.confirmed.muted
                            || a.target.half_db == a.confirmed.half_db
                        {
                            0
                        } else {
                            a.started.saturating_add(BATCH_MS)
                        };
                        Some(expiry.min(due))
                    }
                    None => None,
                }
            }
        }
    }

    /// Use the read start time, not the delivery time, to reject old replies.
    pub fn observe(&mut self, level: Level, sampled: u64, now: u64) {
        if self.ignore_through.is_some_and(|t| sampled <= t) {
            return;
        }
        self.apply_observation(level, sampled, now);
    }

    /// Only for the response to a read issued by this wake turn. Its
    /// request identity establishes ordering even within one clock tick.
    /// Use observe for independent polls and all other readbacks.
    pub fn observe_wake_reply(&mut self, level: Level, sampled: u64, now: u64) {
        if matches!(self.state, State::Wake { at, .. } if sampled >= at) {
            self.apply_observation(level, sampled, now);
        }
    }

    fn apply_observation(&mut self, level: Level, sampled: u64, now: u64) {
        if !within(now, sampled, STALE_MS) || self.active().is_some_and(|a| sampled < a.sampled) {
            return;
        }
        if level.half_db < self.limits.floor {
            self.reset(now);
            return;
        }
        match &mut self.state {
            State::Ready(a) => {
                if a.pending() && !a.fresh(now) {
                    self.reset(now);
                    return;
                }
                if a.sent.is_some_and(|(_, at)| sampled <= at) {
                    return;
                }
                if a.sent.is_some_and(|(sent, _)| level == sent) {
                    a.sent = None;
                } else if a.confirmed != level {
                    // Another control changed the level. Follow it without correcting it.
                    a.sent = None;
                    a.target = level;
                }
                a.confirmed = level;
                a.sampled = sampled;
            }
            state => {
                let pending = *state;
                *state = State::Ready(Active {
                    confirmed: level,
                    target: level,
                    sent: None,
                    sampled,
                    started: now,
                });
                if let State::Wake { at, delta } = pending {
                    if within(now, at, TIMEOUT_MS) {
                        self.adjust(delta, at);
                    }
                }
            }
        }
    }

    pub fn wake_turn(&mut self, steps: i32, now: u64) -> bool {
        if steps == 0 || self.active().is_none_or(Active::pending) {
            return false;
        }
        self.reset(now);
        self.state = State::Wake { at: now, delta: 0 };
        self.turn(steps, now)
    }

    fn fresh(&mut self, now: u64) -> bool {
        if self.active().is_some_and(|a| !a.fresh(now)) {
            self.reset(now);
        }
        self.active().is_some()
    }

    pub fn turn(&mut self, steps: i32, now: u64) -> bool {
        let change = steps.saturating_mul(self.limits.step);
        if let State::Wake { at, delta } = &mut self.state {
            let requested = delta.saturating_add(change).clamp(-MAX_CHANGE, MAX_CHANGE);
            if !within(now, *at, TIMEOUT_MS) || requested == *delta {
                return false;
            }
            *delta = requested;
            return true;
        }
        self.fresh(now) && steps != 0 && self.adjust(change, now)
    }

    fn adjust(&mut self, delta: i32, started: u64) -> bool {
        let State::Ready(a) = &mut self.state else {
            return false;
        };
        if a.confirmed.half_db > self.limits.ceiling {
            return false;
        }
        let base = a.sent.map_or(a.confirmed.half_db, |(l, _)| l.half_db);
        let low = self.limits.floor.max(base.saturating_sub(MAX_CHANGE));
        let high = self.limits.ceiling.min(base.saturating_add(MAX_CHANGE));
        let next = a.target.half_db.saturating_add(delta).clamp(low, high);
        if next == a.target.half_db {
            return false;
        }
        if a.target.half_db == base {
            a.started = started;
        }
        a.target.half_db = next;
        true
    }

    pub fn set_muted(&mut self, muted: bool, now: u64) -> bool {
        if !self.fresh(now) {
            return false;
        }
        let State::Ready(a) = &mut self.state else {
            return false;
        };
        if a.target.muted == muted || (!muted && a.confirmed.half_db > self.limits.ceiling) {
            return false;
        }
        a.target.muted = muted;
        true
    }

    pub fn next(&mut self, now: u64, batch: Batch) -> Option<Command> {
        if matches!(self.state, State::Wake{at, ..} if !within(now, at, TIMEOUT_MS)) {
            self.reset(now);
        }
        if !self.fresh(now) {
            return None;
        }
        let State::Ready(a) = &mut self.state else {
            return None;
        };
        if a.sent.is_some() || a.target == a.confirmed {
            return None;
        }
        // Muting can be immediate. Lower the level before unmuting.
        let mut expected = a.confirmed;
        let command = if a.target.muted && !expected.muted || a.target.half_db == expected.half_db {
            expected.muted = a.target.muted;
            Command::Mute(expected.muted)
        } else {
            if now < a.started || (batch == Batch::Collecting && now - a.started < BATCH_MS) {
                return None;
            }
            expected.half_db = a.target.half_db;
            Command::Volume(expected.half_db)
        };
        a.sent = Some((expected, now));
        Some(command)
    }
}
