//! Receiver compression writes and checked outlet changes use a common
//! deadline and retry budget. Every new outlet write needs its own check.
use super::*;

impl Input {
    fn fresh(self) -> bool {
        self.started <= self.now && self.now - self.started < MAX_AGE
    }
    fn receipt(self) -> bool {
        matches!(
            self.event,
            Event::Checked | Event::Sent | Event::Uncertain | Event::Refused
        )
    }
}

impl Goal {
    fn new(target: Target, source: u64, now: u64) -> Self {
        Self {
            target,
            source,
            operation: 0,
            started: now,
            due: now,
            attempts: 0,
            phase: Phase::Waiting,
        }
    }

    fn compression(&self) -> bool {
        matches!(self.target, Target::Compression(_))
    }

    fn accepts(&self, input: Input) -> bool {
        if !input.receipt() {
            return true;
        }
        if self.operation == 0 || self.operation != input.operation {
            return false;
        }
        match self.phase {
            Phase::Waiting => false,
            Phase::Checking => matches!(
                input.event,
                Event::Checked | Event::Refused | Event::Uncertain
            ),
            Phase::Sending => {
                matches!(input.event, Event::Sent | Event::Refused | Event::Uncertain)
            }
        }
    }

    /// Only a sample that started after dispatch can confirm a command.
    /// A check must also reject a poll that was already in flight.
    fn outcome(&self, input: Input) -> Option<Outcome> {
        let checked = input.event == Event::Checked;
        let fresh = input.fresh();
        let readback = fresh && input.started >= self.started;
        if input.event == Event::Refused
            || (self.phase == Phase::Checking && input.event == Event::Uncertain)
        {
            return Some(Outcome::Refused);
        }
        if self.source != input.source || input.sample == Sample::Changed {
            return Some(Outcome::Changed);
        }
        if input.sample == Sample::Blocked {
            return Some(Outcome::Blocked);
        }
        if self.phase != Phase::Waiting && input.now.saturating_sub(self.started) >= MAX_AGE {
            return Some(Outcome::Unavailable);
        }
        if (self.compression() || checked) && (!fresh || input.sample == Sample::Missing) {
            return Some(Outcome::Unavailable);
        }
        if checked && !readback {
            return Some(Outcome::Unavailable);
        }
        if input.sample == Sample::Matches {
            if self.attempts == 0 && (self.compression() || checked) {
                return Some(Outcome::Already);
            }
            if self.attempts > 0 && readback {
                return Some(Outcome::Confirmed);
            }
        }
        let due = self.compression() && self.phase == Phase::Waiting && input.now >= self.due;
        if (checked || due) && self.attempts >= input.limit {
            return Some(Outcome::Timeout);
        }
        None
    }

    fn advance(&mut self, input: Input, selected: bool, next: &mut u64) -> Step {
        if !self.accepts(input) {
            return Step::Ignored;
        }
        if let Some(outcome) = self.outcome(input) {
            return Step::Finished(outcome);
        }
        if input.receipt() {
            self.phase = Phase::Waiting;
        }
        let checked = input.event == Event::Checked;
        if self.phase != Phase::Waiting
            || input.now < self.due
            || !input.available
            || !(selected || checked || input.event == Event::Retry)
        {
            return Step::Pending;
        }
        if self.compression() && self.attempts > 0 && input.started < self.started {
            return Step::Finished(Outcome::Unavailable);
        }
        self.started = input.now;
        self.operation = issue(next);
        if !self.compression() && !checked {
            self.phase = Phase::Checking;
            return Step::Issue(Effect::Check);
        }
        self.phase = Phase::Sending;
        self.attempts += 1;
        self.due = input.now.saturating_add(input.timeout);
        Step::Issue(Effect::Write)
    }
}

enum Step {
    Ignored,
    Pending,
    Issue(Effect),
    Finished(Outcome),
}

impl Direct {
    fn select(&mut self, target: Target, input: Input, report: &mut Report) -> bool {
        if !input.available
            || !input.fresh()
            || input.source == 0
            || !matches!(input.sample, Sample::Different | Sample::Matches)
        {
            return false;
        }
        if self
            .goal
            .as_ref()
            .is_some_and(|goal| goal.target == target && goal.source == input.source)
        {
            // A duplicate press cannot restart the budget or issue another job.
            return false;
        }
        report.selected = true;
        report.replaced = self.goal.is_some();
        self.notice = 0;
        self.goal = Some(Goal::new(target, input.source, input.now));
        true
    }

    pub(super) fn absolute(&mut self, input: Input, report: &mut Report) -> Outcome {
        if let Event::Select(target) = input.event
            && !self.select(target, input, report)
        {
            return Outcome::Ignored;
        }
        let Some(goal) = &mut self.goal else {
            return match input.event {
                Event::Observe | Event::Retry => Outcome::None,
                _ => Outcome::Ignored,
            };
        };
        match goal.advance(input, report.selected, &mut self.next) {
            Step::Pending => Outcome::None,
            Step::Ignored => Outcome::Ignored,
            Step::Issue(effect) => {
                report.effect = effect;
                Outcome::None
            }
            Step::Finished(outcome) => {
                if goal.compression() {
                    if matches!(
                        outcome,
                        Outcome::Already | Outcome::Confirmed | Outcome::Timeout
                    ) {
                        self.notice = input.now.saturating_add(NOTICE);
                    }
                    report.satisfied |= matches!(outcome, Outcome::Already | Outcome::Confirmed);
                }
                self.goal = None;
                outcome
            }
        }
    }
}
