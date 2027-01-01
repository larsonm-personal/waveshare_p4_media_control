#![no_std]
#![forbid(unsafe_code)]
//! Serial reconciliation without clocks, callbacks or device dependencies.

use core::num::{NonZeroU32, NonZeroU64};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Sample {
    /// None when the value is missing or has expired.
    pub started: Option<u64>,
    /// Receipt time of the first uninterrupted observation of this value.
    pub stable: u64,
}
impl Sample {
    /// Check age separately from the hold interval. Times in the future
    /// and observations at the lifetime limit are ineligible.
    pub fn fresh(self, now: u64, lifetime: u64) -> bool {
        self.stable <= now
            && self
                .started
                .is_some_and(|at| at <= now && now - at < lifetime)
    }
    pub fn at_least(self, threshold: u64) -> bool {
        self.started.is_some_and(|at| at >= threshold)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gate<K> {
    Open,
    Wait(u64),
    Read(K),
}

/// All supplied dependencies are already in the requested state. Recheck
/// every one at or after the end of the *latest* stability interval.
/// Use [Sample::fresh] to reject missing, stale and future observations
/// before calling. Track the observed values and their identities separately.
pub fn hold<K>(
    dependencies: impl Iterator<Item = (K, Sample)> + Clone,
    delay: u64,
    now: u64,
) -> Gate<K> {
    let Some(since) = dependencies.clone().map(|(_, v)| v.stable).max() else {
        return Gate::Open;
    };
    let due = since.saturating_add(delay);
    if now < due {
        return Gate::Wait(due - now);
    }
    for (key, v) in dependencies {
        if !v.at_least(due) {
            return Gate::Read(key);
        }
    }
    Gate::Open
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    timeout: NonZeroU64,
    attempts: NonZeroU32,
}
impl Limits {
    pub fn new(timeout: u64, attempts: u32) -> Option<Self> {
        Some(Self {
            timeout: NonZeroU64::new(timeout)?,
            attempts: NonZeroU32::new(attempts)?,
        })
    }
    pub fn duration(self) -> u64 {
        self.timeout
            .get()
            .saturating_mul(self.attempts.get().into())
    }
    pub fn interval(self) -> u64 {
        self.timeout.get()
    }
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Window {
    stop_at: u64,
    inherited_until: u64,
    first: bool,
    inherited: bool,
    active: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Wait {
    Done,
    Until {
        remaining: u64,
        attempt: u32,
        inherited: bool,
    },
    Failed(u32),
}

impl Window {
    /// Begin a run in caller-supplied time units. Call [Self::begin_poll]
    /// if there is no unresolved write from an earlier run.
    pub fn start(&mut self, now: u64, run_for: u64, limits: Limits) {
        *self = Self {
            stop_at: now.saturating_add(run_for),
            inherited_until: now.saturating_add(limits.duration()),
            active: true,
            first: true,
            inherited: false,
        };
    }
    pub fn running(&self) -> bool {
        self.active
    }
    /// The absolute end of this run, including any inherited write.
    pub fn deadline(&self) -> Option<u64> {
        self.active.then_some(self.stop_at)
    }
    pub fn expired(&self, now: u64) -> bool {
        now >= self.stop_at
    }
    pub fn extend(&mut self, delay: u64) {
        self.stop_at = self.stop_at.saturating_add(delay);
    }
    /// Stop waiting. This cannot undo a command or invalidate a reply
    /// elsewhere. The owner must discard late replies for this run.
    pub fn cancel(&mut self) {
        *self = Self::default();
    }
    /// Begin an ordinary poll only after the previous write is resolved.
    pub fn begin_poll(&mut self) {
        self.first = false;
        self.inherited = false;
    }
    /// An accepted write can be confirmed or time out. It cannot be issued again here.
    pub fn wait<K>(&mut self, budget: &mut Budget<K>, now: u64, limits: Limits) -> Wait {
        if !self.active {
            return Wait::Done;
        }
        if self.first {
            self.first = false;
            self.inherited = true;
            self.extend(limits.duration());
        }
        let interval = limits.interval();
        let max = limits.attempts.get();
        let end = if self.inherited {
            self.inherited_until
        } else {
            budget.deadline.saturating_add(
                u64::from(max.saturating_sub(budget.attempt)).saturating_mul(interval),
            )
        };
        let attempt = if now >= end {
            max
        } else {
            max.saturating_sub(((end - now - 1) / interval).min(u64::from(max)) as u32)
        };
        let deadline = core::cmp::min(end, self.stop_at);
        if now >= deadline {
            self.cancel();
            return Wait::Failed(attempt);
        }
        if !self.inherited && attempt > budget.attempt {
            budget.deadline = budget
                .deadline
                .saturating_add(interval.saturating_mul(u64::from(attempt - budget.attempt)));
            budget.attempt = attempt;
            budget.sent = false;
        }
        Wait::Until {
            remaining: deadline - now,
            attempt,
            inherited: self.inherited,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Next {
    Write,
    Confirm,
    Read,
    Exhausted,
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Budget<K> {
    deadline: u64,
    attempt: u32,
    key: K,
    sent: bool,
}

impl<K: Copy> Budget<K> {
    pub fn key(&self) -> Option<K> {
        (self.attempt != 0).then_some(self.key)
    }
    pub fn sent(&self) -> bool {
        self.sent
    }
    pub fn attempt(&self) -> u32 {
        self.attempt
    }
    /// `keep` preserves an unresolved older request through a gap in another
    /// signal. Supply a retry observation only for a guarded absolute write.
    pub fn advance(
        &mut self,
        key: K,
        keep: bool,
        write: bool,
        retry: Option<Sample>,
        now: u64,
        limits: Limits,
    ) -> Next {
        let deadline = now.saturating_add(limits.interval());
        if !keep || self.attempt == 0 {
            *self = Self {
                deadline,
                attempt: 1,
                key,
                sent: false,
            };
        } else if now >= self.deadline {
            if self.attempt >= limits.attempts.get() {
                return Next::Exhausted;
            }
            self.attempt += 1;
            self.sent = false;
            self.deadline = deadline;
        }
        if !write {
            return Next::Read;
        }
        if self.sent {
            return Next::Confirm;
        }
        if self.attempt > 1
            && retry.is_some_and(|sample| {
                !sample.at_least(self.deadline.saturating_sub(limits.interval()))
            })
        {
            return Next::Read;
        }
        self.key = key;
        self.sent = true;
        self.deadline = deadline;
        Next::Write
    }
}
