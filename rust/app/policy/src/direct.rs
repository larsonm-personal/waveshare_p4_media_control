//! Absolute equipment buttons share one owner. Lighting is a separate
//! one-shot channel. Neither a timer nor a receipt counts as an observation.
use crate::scene::MAX_AGE;

mod goal;
mod turn;
pub use turn::{Answer, Choice, LightingResult, Observation, Reply, Trigger, Turn};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Compression(u32),
    Outlet { slot: u32, on: bool },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sample {
    #[default]
    Missing,
    Changed,
    Blocked,
    Different,
    Matches,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Select(Target),
    Observe,
    Retry,
    Checked,
    Sent,
    Uncertain,
    Refused,
    Cancel,
    Reset,
}

#[derive(Clone, Copy)]
struct Input {
    pub now: u64,
    pub event: Event,
    pub source: u64,
    pub operation: u64,
    pub started: u64,
    pub sample: Sample,
    pub limit: u32,
    pub timeout: u64,
    pub available: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Effect {
    #[default]
    None,
    Check,
    Write,
    Activate,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    None,
    Already,
    Confirmed,
    Changed,
    Blocked,
    Unavailable,
    Refused,
    Timeout,
    Cancelled,
    Ignored,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Report {
    pub operation: u64,
    pub light: u64,
    pub wait: Option<u64>,
    pub notice: u64,
    pub lighting: bool,
    pub satisfied: bool,
    pub attempt: u32,
    pub replaced: bool,
    pub selected: bool,
    pub effect: Effect,
    pub outcome: Outcome,
    pub previous: Outcome,
    pub light_outcome: Option<LightingResult>,
    pub answer: Option<Answer>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Waiting,
    Checking,
    Sending,
}

struct Goal {
    target: Target,
    source: u64,
    operation: u64,
    started: u64,
    due: u64,
    attempts: u32,
    phase: Phase,
}

#[derive(Clone, Copy)]
struct Light {
    operation: u64,
    source: u64,
    until: u64,
}
impl Light {
    fn valid(self, source: u64, now: u64) -> bool {
        now < self.until && self.source == source
    }
}

fn issue(next: &mut u64) -> u64 {
    *next = next.wrapping_add(1).max(1);
    *next
}

#[derive(Default)]
pub struct Direct {
    goal: Option<Goal>,
    next: u64,
    light: Option<Light>,
    notice: u64,
    lights_notice: u64,
}

pub const NOTICE: u64 = 2500;

impl Direct {
    /// Only an in-flight check or setter may reach a worker.
    pub(crate) fn issuing(&self) -> Option<(Target, Effect, u64)> {
        let g = self.goal.as_ref()?;
        let effect = match g.phase {
            Phase::Waiting => return None,
            Phase::Checking => Effect::Check,
            Phase::Sending => Effect::Write,
        };
        Some((g.target, effect, g.started.saturating_add(MAX_AGE)))
    }

    pub(crate) fn light_deadline(&self) -> u64 {
        self.light.map_or(0, |light| light.until)
    }

    pub fn operations(&self) -> (u64, u64) {
        (
            self.goal.as_ref().map_or(0, |g| g.operation),
            self.light.map_or(0, |l| l.operation),
        )
    }

    // The scheduler and the standalone adapter use the same absolute
    // deadline. Repainting a notice never grants the worker another retry.
    pub fn deadline(&self) -> Option<u64> {
        let next = self.goal.as_ref().map(|g| {
            if g.phase == Phase::Waiting {
                g.due
            } else {
                g.started.saturating_add(MAX_AGE)
            }
        });
        if let Some(light) = self.light {
            Some(next.map_or(light.until, |t| t.min(light.until)))
        } else {
            next
        }
    }

    fn advance(&mut self, i: Input) -> Report {
        let mut r = Report::default();
        r.outcome = self.apply(i, &mut r);
        self.finish(i.now, r)
    }

    fn apply(&mut self, input: Input, report: &mut Report) -> Outcome {
        match input.event {
            Event::Reset => {
                self.goal = None;
                self.notice = 0;
                self.light = None;
                self.lights_notice = 0;
                Outcome::None
            }
            Event::Cancel => {
                self.notice = 0;
                if self.goal.take().is_some() {
                    Outcome::Cancelled
                } else {
                    Outcome::None
                }
            }
            _ => self.absolute(input, report),
        }
    }

    fn start_light(&mut self, now: u64, source: u64) -> bool {
        if self.light.is_some() || source == 0 {
            return false;
        }
        self.light = Some(Light {
            operation: issue(&mut self.next),
            source,
            until: now.saturating_add(MAX_AGE),
        });
        self.lights_notice = 0;
        true
    }

    /// A lighting activation has no readback. Resolve it exactly once.
    /// A reply for a different operation never finishes the current one.
    fn observe_light(
        &mut self,
        now: u64,
        source: u64,
        reply: Option<Reply<LightingResult>>,
    ) -> Option<LightingResult> {
        let light = self.light?;
        if reply.is_some_and(|r| r.operation != light.operation) {
            return None;
        }
        let result = if light.valid(source, now) {
            reply?.result
        } else {
            LightingResult::Uncertain
        };
        self.light = None;
        self.lights_notice = now.saturating_add(NOTICE);
        Some(result)
    }

    fn finish(&self, now: u64, mut report: Report) -> Report {
        if let Some(g) = &self.goal {
            report.operation = g.operation;
            report.attempt = g.attempts;
        }
        report.wait = self.deadline().map(|at| at.saturating_sub(now));
        report.light = self.light.map_or(0, |l| l.operation);
        report.lighting = self.lights_notice > now;
        // Lighting has priority. Never restart a hidden receiver message.
        report.notice = if report.lighting {
            self.lights_notice
        } else {
            self.notice
        }
        .saturating_sub(now);
        report
    }

    /// Project just the still outstanding HA request. A late or unrelated
    /// device result cannot grant the worker a new service call.
    pub fn assignment(
        &self,
        operation: u64,
        source: u64,
        now: u64,
    ) -> Option<crate::assistant::Intent> {
        use crate::assistant::Intent;
        if operation == 0 || source == 0 {
            return None;
        }
        if let Some(light) = self.light
            && light.operation == operation
        {
            return light.valid(source, now).then_some(Intent::Activate);
        }
        let goal = self.goal.as_ref()?;
        if goal.operation != operation
            || goal.source != source
            || now < goal.started
            || now - goal.started >= MAX_AGE
        {
            return None;
        }
        match (goal.target, goal.phase) {
            (Target::Outlet { slot, .. }, Phase::Checking) => Some(Intent::Check(slot)),
            (Target::Outlet { slot, on }, Phase::Sending) => Some(Intent::Set(slot, on)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
