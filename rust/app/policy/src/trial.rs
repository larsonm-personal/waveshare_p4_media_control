//! Explicit one-step receiver trial. This is deliberately separate from
//! normal volume batching. Arm once, allow one downward half-step, then
//! observe. Neither disconnect nor an ambiguous result can enable a retry.
use confirmed_volume::STALE_MS;
const ARM_MS: u64 = 10_000;
const POLL_MS: u64 = 1_000;
const RETRY_MS: u64 = 250;
const BACKOFF_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    New,
    Watching,
    Armed,
    Queued,
    Checking,
    Confirmed,
    Stopped,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    None,
    Invalid,
    Armed,
    Dispatch,
    Timeout,
    Confirmed,
    ReadAgain,
    Unconfirmed,
    ChangedSource,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Copy)]
pub struct Reading {
    pub sampled: u64,
    pub half_db: Option<i32>,
    pub audible: bool,
    pub same_source: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum Event {
    Start(i32),
    Arm,
    Cancel,
    Turn(i32),
    Tick,
    Dispatch,
    Observe(Reading),
    Skipped,
    Failure,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Report {
    pub phase: Phase,
    pub target: i32,
    pub outcome: Outcome,
    pub deadline: u64,
    pub next_read: u64,
    pub valid_until: u64,
    pub requested: u64,
    pub retries: u8,
    pub at_start: bool,
    pub replace: bool,
    pub expired: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Trial {
    report: Report,
    sample: Option<u64>,
    dispatched: u64,
}

impl Trial {
    fn ready(&self, now: u64) -> bool {
        self.report.at_start && now < self.report.valid_until
    }
    fn cancel(&mut self) {
        if matches!(self.report.phase, Phase::Armed | Phase::Queued) {
            self.report.phase = Phase::Watching;
        }
    }
    fn tick(&mut self, now: u64) {
        if self.report.phase == Phase::Checking && now >= self.report.deadline {
            self.report.phase = Phase::Stopped;
            self.report.outcome = Outcome::Timeout;
        } else if now >= self.report.deadline || !self.ready(now) {
            self.cancel();
        }
    }
    fn clear(&mut self) {
        self.report.at_start = false;
        self.report.valid_until = 0;
        self.sample = None;
    }
    fn failed(&mut self, now: u64) {
        self.clear();
        self.cancel();
        self.report.next_read = now.saturating_add(BACKOFF_MS);
        if self.report.phase == Phase::Checking {
            self.report.phase = Phase::Stopped;
            self.report.outcome = Outcome::Failed;
        }
    }

    fn observe(&mut self, r: Reading, now: u64) {
        // A read already in progress cannot confirm a later write.
        if r.sampled > now || now - r.sampled >= STALE_MS {
            self.report.expired = true;
            self.failed(now);
            return;
        }
        if self.sample.is_some_and(|at| r.sampled < at)
            || (self.report.phase == Phase::Checking && r.sampled < self.dispatched)
        {
            return;
        }
        self.sample = Some(r.sampled);
        self.report.replace = true;
        self.report.valid_until = r.sampled.saturating_add(STALE_MS);
        self.report.next_read = now.saturating_add(POLL_MS);
        self.report.at_start = r.audible && r.half_db == Some(self.report.target + 1);
        if !r.same_source || !self.report.at_start {
            self.cancel();
        }
        if self.report.phase != Phase::Checking {
            return;
        }
        if !r.audible || !r.same_source {
            self.report.phase = Phase::Stopped;
            self.report.outcome = Outcome::ChangedSource;
        } else if r.half_db == Some(self.report.target) {
            self.report.phase = Phase::Confirmed;
            self.report.outcome = Outcome::Confirmed;
        } else if self.report.at_start && self.report.retries < 2 {
            self.report.retries += 1;
            self.report.next_read = now.saturating_add(RETRY_MS);
            self.report.outcome = Outcome::ReadAgain;
        } else {
            self.report.phase = Phase::Stopped;
            self.report.outcome = Outcome::Unconfirmed;
        }
    }

    pub fn apply(&mut self, event: Event, now: u64) -> Option<Report> {
        if (self.report.phase == Phase::New) != matches!(event, Event::Start(_)) {
            return None;
        }
        self.report.outcome = Outcome::None;
        self.report.replace = false;
        self.report.expired = false;
        if matches!(
            event,
            Event::Turn(_) | Event::Dispatch | Event::Observe(_) | Event::Tick
        ) {
            self.tick(now);
        }
        match event {
            Event::Start(start) => {
                if (-159..=-1).contains(&start) {
                    self.report.target = start - 1;
                    self.report.phase = Phase::Watching;
                } else {
                    self.report.phase = Phase::Stopped;
                    self.report.outcome = Outcome::Invalid;
                }
            }
            Event::Arm if self.report.phase == Phase::Watching && self.ready(now) => {
                self.report.phase = Phase::Armed;
                self.report.outcome = Outcome::Armed;
                self.report.deadline = now.saturating_add(ARM_MS);
            }
            Event::Cancel | Event::Turn(1..) => self.cancel(),
            Event::Turn(steps) if steps < 0 && self.report.phase == Phase::Armed => {
                self.report.phase = Phase::Queued;
                self.report.requested = now;
                self.report.deadline = now.saturating_add(STALE_MS);
            }
            Event::Dispatch if self.report.phase == Phase::Queued => {
                self.dispatched = now;
                self.report.phase = Phase::Checking;
                self.report.outcome = Outcome::Dispatch;
            }
            Event::Observe(r) => self.observe(r, now),
            Event::Failure => self.failed(now),
            Event::Skipped if matches!(self.report.phase, Phase::Checking | Phase::Stopped) => {
                // The final native guard can answer after the UI timeout.
                self.clear();
                self.report.next_read = now;
                self.report.phase = Phase::Stopped;
                self.report.outcome = Outcome::Skipped;
            }
            _ => {}
        }
        Some(self.report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(at: u64, value: i32) -> Event {
        Event::Observe(Reading {
            sampled: at,
            half_db: Some(value),
            audible: true,
            same_source: true,
        })
    }
    fn queued() -> Trial {
        let mut t = Trial::default();
        let start = t.apply(Event::Start(-90), 0).unwrap();
        assert_eq!(start.target, -91);
        t.apply(sample(1, -90), 2);
        assert_eq!(t.apply(Event::Arm, 3).unwrap().phase, Phase::Armed);
        assert_eq!(t.apply(Event::Turn(-20), 4).unwrap().phase, Phase::Queued);
        t
    }
    #[test]
    fn one_step_never_retries_a_write() {
        let mut t = queued();
        assert_eq!(
            t.apply(Event::Dispatch, 5).unwrap().outcome,
            Outcome::Dispatch
        );
        assert!(!t.apply(sample(3, -91), 10).unwrap().replace);
        for (at, n) in [(11, 1), (261, 2)] {
            let result = t.apply(sample(at, -90), at).unwrap();
            assert_eq!(result.outcome, Outcome::ReadAgain);
            assert_eq!(result.retries, n);
            assert_eq!(result.next_read, at + 250);
            assert_eq!(t.apply(Event::Dispatch, at).unwrap().outcome, Outcome::None);
        }
        let result = t.apply(sample(511, -90), 511).unwrap();
        assert_eq!(result.outcome, Outcome::Unconfirmed);
        assert!(t.apply(Event::Start(-90), 540).is_none());
        assert_eq!(t.apply(Event::Arm, 550).unwrap().phase, Phase::Stopped);
    }
    #[test]
    fn expiry_replacement_or_disconnect_revokes_a_queued_step() {
        for event in [
            Event::Cancel,
            Event::Failure,
            Event::Turn(1),
            sample(5, -89),
            Event::Observe(Reading {
                sampled: 5,
                half_db: Some(-90),
                audible: true,
                same_source: false,
            }),
        ] {
            let mut t = queued();
            t.apply(event, 5);
            t.apply(sample(6, -90), 7);
            assert_eq!(t.apply(Event::Dispatch, 8).unwrap().phase, Phase::Watching);
        }
        assert_eq!(
            queued().apply(Event::Dispatch, 3001).unwrap().phase,
            Phase::Watching
        );
    }
    #[test]
    fn late_receipt_never_confirms_after_failure() {
        let mut t = queued();
        t.apply(Event::Dispatch, 7);
        for (mut trial, event) in [(t, Event::Failure), (t, Event::Skipped), (t, Event::Tick)] {
            trial.apply(event, 3004);
            assert_eq!(
                trial.apply(sample(3010, -91), 3010).unwrap().phase,
                Phase::Stopped
            );
            assert_eq!(
                trial.apply(Event::Dispatch, 3011).unwrap().outcome,
                Outcome::None
            );
        }
        assert_eq!(
            t.apply(sample(8, -91), 9).unwrap().outcome,
            Outcome::Confirmed
        );
    }
}
