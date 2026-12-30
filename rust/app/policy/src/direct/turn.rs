//! One sampled turn, including any results that arrived before the press.
//! Process the old identities first. A turn may spend at most one worker slot.
use super::{Direct, Effect, Event, Input, Outcome, Report, Sample, Target};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trigger {
    #[default]
    Observe,
    Retry,
    Reset,
    Cancel,
}

/// Keep the worker's operation ID and its result together. A result can
/// only be applied to the channel that issued it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reply<T> {
    pub operation: u64,
    pub result: T,
}

impl<T> Reply<T> {
    pub fn new(operation: u64, result: T) -> Self {
        Self { operation, result }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Checked,
    Sent,
    Uncertain,
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightingResult {
    Accepted,
    Refused,
    Uncertain,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    #[default]
    None,
    Light,
    Button(Target),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Observation {
    pub source: u64,
    pub started: u64,
    pub sample: Sample,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Turn {
    pub trigger: Trigger,
    pub timeout: u64,
    pub limit: u32,
    pub available: bool,
    pub assistant: u64,
    pub direct: Option<Reply<Answer>>,
    pub lighting: Option<Reply<LightingResult>>,
    pub current: Observation,
    pub choice: Choice,
    pub candidate: Observation,
}

impl Direct {
    pub fn turn(&mut self, now: u64, turn: Turn) -> Report {
        let current = Input {
            now,
            event: Event::Observe,
            source: turn.current.source,
            operation: 0,
            started: turn.current.started,
            sample: turn.current.sample,
            limit: turn.limit,
            timeout: turn.timeout,
            available: turn.available,
        };

        match turn.trigger {
            Trigger::Reset => {
                return self.advance(Input {
                    event: Event::Reset,
                    ..current
                });
            }
            Trigger::Cancel => {
                return self.advance(Input {
                    event: Event::Cancel,
                    ..current
                });
            }
            Trigger::Observe | Trigger::Retry => {}
        }
        let mut report = Report {
            light_outcome: self.observe_light(now, turn.assistant, turn.lighting),
            ..Report::default()
        };

        // A successful check may immediately claim the one write. A stale
        // receipt must not be shown as a delivery for the next target.
        if self.goal.is_some()
            && let Some(reply) = turn.direct
        {
            let event = match reply.result {
                Answer::Checked => Event::Checked,
                Answer::Sent => Event::Sent,
                Answer::Uncertain => Event::Uncertain,
                Answer::Refused => Event::Refused,
            };
            report.previous = self.apply(
                Input {
                    event,
                    operation: reply.operation,
                    ..current
                },
                &mut report,
            );
            if report.previous != Outcome::Ignored {
                report.answer = Some(reply.result);
            }
        }
        if report.effect == Effect::None {
            match turn.choice {
                Choice::None => (),
                Choice::Light => {
                    if turn.available && self.start_light(now, turn.assistant) {
                        report.effect = Effect::Activate;
                    }
                }
                Choice::Button(target) => {
                    report.outcome = self.apply(
                        Input {
                            event: Event::Select(target),
                            source: turn.candidate.source,
                            started: turn.candidate.started,
                            sample: turn.candidate.sample,
                            ..current
                        },
                        &mut report,
                    );
                }
            }
        }

        // An ignored press still lets readback settle the previous goal.
        if self.goal.is_some()
            && !report.selected
            && !matches!(report.effect, Effect::Check | Effect::Write)
        {
            report.outcome = self.apply(
                Input {
                    event: if turn.trigger == Trigger::Retry {
                        Event::Retry
                    } else {
                        Event::Observe
                    },
                    available: turn.available && report.effect == Effect::None,
                    ..current
                },
                &mut report,
            );
        }
        self.finish(now, report)
    }
}
