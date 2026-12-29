//! Absolute equipment buttons share one owner. Lighting is a separate
//! one-shot channel. Neither a timer nor a receipt counts as an observation.
use crate::scene::MAX_AGE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Compression(u32),
    Outlet { slot: u32, on: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    Missing,
    Changed,
    Blocked,
    Different,
    Matches,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Select(Target),
    Observe,
    Retry,
    Checked,
    Sent,
    Uncertain,
    Refused,
    Cancel,
    Light,
    LightTick,
    Accepted,
    Denied,
    Lost,
    Reset,
}

#[derive(Clone, Copy)]
pub struct Input {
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
    Accepted,
    Denied,
    Lost,
    Ignored,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Report {
    pub operation: u64,
    pub light: u64,
    pub wait: Option<u64>,
    pub notice: u64,
    pub lights_notice: u64,
    pub attempt: u32,
    pub replaced: bool,
    pub selected: bool,
    pub effect: Effect,
    pub outcome: Outcome,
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

#[derive(Default)]
pub struct Direct {
    goal: Option<Goal>,
    next: u64,
    light: u64,
    light_until: u64,
    light_source: u64,
    notice: u64,
    lights_notice: u64,
}

const NOTICE: u64 = 2500;

impl Direct {
    pub fn advance(&mut self, i: Input) -> Report {
        let mut report = Report::default();
        let now = i.now;
        report.outcome = match i.event {
            Event::Reset => {
                self.goal = None;
                self.notice = 0;
                self.light = 0;
                self.lights_notice = 0;
                Outcome::None
            }
            Event::Light if self.light == 0 && i.available && i.source != 0 => {
                self.light_source = i.source;
                self.light = self.issue();
                self.light_until = now.saturating_add(MAX_AGE);
                self.lights_notice = 0;
                report.effect = Effect::Activate;
                Outcome::None
            }
            Event::Light => Outcome::Ignored,
            Event::LightTick
                if self.light != 0
                    && (now >= self.light_until || i.source != self.light_source) =>
            {
                self.light = 0;
                self.lights_notice = now.saturating_add(NOTICE);
                Outcome::Lost
            }
            Event::LightTick => Outcome::Ignored,
            Event::Accepted | Event::Denied | Event::Lost => {
                if i.operation == 0 || i.operation != self.light {
                    Outcome::Ignored
                } else {
                    self.light = 0;
                    self.lights_notice = now.saturating_add(NOTICE);
                    match i.event {
                        _ if i.source != self.light_source || now >= self.light_until => {
                            Outcome::Lost
                        }
                        Event::Accepted => Outcome::Accepted,
                        Event::Denied => Outcome::Denied,
                        _ => Outcome::Lost,
                    }
                }
            }
            _ => self.absolute(i, &mut report),
        };
        if let Some(g) = &self.goal {
            report.operation = g.operation;
            report.attempt = g.attempts;
            // A worker can be retired during a read, without a completion.
            // Drop the binding when its evidence expires. Never resend on silence.
            let deadline = if g.phase == Phase::Waiting {
                g.due
            } else {
                g.started.saturating_add(MAX_AGE)
            };
            report.wait = Some(deadline.saturating_sub(now));
        }
        if self.light != 0 {
            let wait = self.light_until.saturating_sub(now);
            report.wait = Some(report.wait.unwrap_or(wait).min(wait));
        }
        report.light = self.light;
        report.notice = self.notice.saturating_sub(now);
        report.lights_notice = self.lights_notice.saturating_sub(now);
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
        if self.light == operation {
            return (now < self.light_until && source == self.light_source)
                .then_some(Intent::Activate);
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

    fn issue(&mut self) -> u64 {
        self.next = self.next.wrapping_add(1).max(1);
        self.next
    }

    fn absolute(&mut self, i: Input, r: &mut Report) -> Outcome {
        let now = i.now;
        if i.event == Event::Cancel {
            self.notice = 0;
            return if self.goal.take().is_some() {
                Outcome::Cancelled
            } else {
                Outcome::None
            };
        }
        let fresh = i.started <= now && now - i.started < MAX_AGE;
        if let Event::Select(target) = i.event {
            if !i.available
                || !fresh
                || i.source == 0
                || !matches!(i.sample, Sample::Different | Sample::Matches)
            {
                return Outcome::Ignored;
            }
            if self
                .goal
                .as_ref()
                .is_some_and(|g| g.target == target && g.source == i.source)
            {
                // The regular observation immediately after the press can settle
                // the old goal. Never restart the budget or issue a second job.
                return Outcome::Ignored;
            }
            r.selected = true;
            r.replaced = self.goal.is_some();
            self.notice = 0;
            self.goal = Some(Goal {
                target,
                source: i.source,
                operation: 0,
                started: now,
                due: now,
                attempts: 0,
                phase: Phase::Waiting,
            });
        }
        let Some(g) = self.goal.as_mut() else {
            return if matches!(i.event, Event::Observe | Event::Retry) {
                Outcome::None
            } else {
                Outcome::Ignored
            };
        };
        let compression = matches!(g.target, Target::Compression(_));
        let receipt = matches!(
            i.event,
            Event::Checked | Event::Sent | Event::Uncertain | Event::Refused
        );
        if receipt
            && (g.operation == 0
                || g.operation != i.operation
                || !matches!(
                    (g.phase, i.event),
                    (
                        Phase::Checking,
                        Event::Checked | Event::Refused | Event::Uncertain
                    ) | (
                        Phase::Sending,
                        Event::Sent | Event::Uncertain | Event::Refused
                    )
                ))
        {
            return Outcome::Ignored;
        }
        let checked = i.event == Event::Checked;
        let readback = fresh && i.started >= g.started;
        let done = if i.event == Event::Refused
            || (g.phase == Phase::Checking && i.event == Event::Uncertain)
        {
            Outcome::Refused
        } else if g.source != i.source || i.sample == Sample::Changed {
            Outcome::Changed
        } else if i.sample == Sample::Blocked {
            Outcome::Blocked
        } else if (g.phase != Phase::Waiting && now.saturating_sub(g.started) >= MAX_AGE)
            || (compression || checked) && (!fresh || i.sample == Sample::Missing)
            || (checked && !readback)
        {
            // A poll already in flight at the start of a check grants no write.
            Outcome::Unavailable
        } else if i.sample == Sample::Matches
            && ((compression && g.attempts == 0) || (readback && (checked || g.attempts > 0)))
        {
            if g.attempts == 0 {
                Outcome::Already
            } else {
                Outcome::Confirmed
            }
        } else if (checked || (compression && g.phase == Phase::Waiting && now >= g.due))
            && g.attempts >= i.limit
        {
            Outcome::Timeout
        } else {
            if receipt {
                g.phase = Phase::Waiting;
            }
            let eligible = g.phase == Phase::Waiting
                && now >= g.due
                && i.available
                && (r.selected || checked || i.event == Event::Retry);
            if !eligible {
                return Outcome::None;
            }
            if compression && g.attempts > 0 && !readback {
                // Never base a retry on the observation preceding the last write.
                Outcome::Unavailable
            } else {
                let check = !compression && !checked;
                g.phase = if check {
                    Phase::Checking
                } else {
                    Phase::Sending
                };
                g.started = now;
                if !check {
                    g.attempts += 1;
                    g.due = now.saturating_add(i.timeout);
                }
                self.next = self.next.wrapping_add(1).max(1);
                g.operation = self.next;
                r.effect = if check { Effect::Check } else { Effect::Write };
                return Outcome::None;
            }
        };
        if compression
            && matches!(
                done,
                Outcome::Already | Outcome::Confirmed | Outcome::Timeout
            )
        {
            self.notice = now.saturating_add(NOTICE);
        }
        self.goal = None;
        done
    }
}

#[cfg(test)]
mod tests;
