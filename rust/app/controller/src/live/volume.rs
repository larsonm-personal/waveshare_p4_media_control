//! The policy session owns the pending volume command and its ticket.
//! Worker evidence takes precedence over a newer unrelated status poll.
use super::{Effects, Order, Outcome};
use avr_control::owned::Reading as Receiver;
use puck_policy::{
    dial::Controls,
    level::{session::*, *},
};
pub use puck_room::device::volume::{Evidence, sample};
use puck_room::{Log, half_db};

use std::sync::Arc;

fn message(reason: Stop) -> &'static str {
    match reason {
        Stop::LimitMissing => {
            "Set volume_ceiling_db in room.jsonc to enable Denon volume and mute."
        }
        Stop::Unavailable => "Check Denon input, volume and mute. No command sent.",
        Stop::Limit => "Denon volume limit. No command sent.",
        Stop::Blocked => "Denon changed or unavailable. No command sent.",
        Stop::Uncertain => "Denon reply lost. Check the current level. No write retry.",
        Stop::Source => "Denon input changed or readback unavailable. Cleared pending turns.",
        Stop::Expired => "Denon confirmation timed out. Cleared pending turns.",
        Stop::Unchanged => "Denon level unchanged. No write retry.",
        Stop::External => "Denon level changed elsewhere. Cleared pending turns.",
        Stop::Busy => "Wait for the receiver.",
    }
}

pub struct Update<'a> {
    pub now: u64,
    pub completion: Outcome,
    pub receiver: Option<&'a Arc<Receiver>>,
    pub ceiling: Option<f64>,
    pub input: Result<Option<Input>, Stop>,
}

pub struct Volume {
    pub session: Session,
    pub source: u64,
    // Keep a reference to the reading used for this gesture. Local replay
    // has no worker generation, so it must compare the actual input and mode.
    before: Option<Arc<Receiver>>,
    times: Option<(u64, u64)>,
    evidence: Option<Evidence>,
}

impl Default for Volume {
    fn default() -> Self {
        Self {
            session: Session::default(),
            source: 1,
            before: None,
            times: None,
            evidence: None,
        }
    }
}

fn reading(
    level: Option<Level>,
    source: u64,
    started: u64,
    received: u64,
    now: u64,
) -> Option<Reading> {
    if source == 0 || started > received || received > now {
        return None;
    }
    Some(Reading {
        level: level?,
        source,
        started,
    })
}

impl Volume {
    pub fn due(&self, now: u64) -> bool {
        self.session.deadline().is_some_and(|at| now >= at)
    }

    pub fn reset(&mut self, controls: &mut Controls, now: u64) {
        let _ = self.session.step(now, Event::Reset, None, None, true);
        self.before = None;
        self.evidence = None;
        controls.cancel_level();
    }

    pub fn supply(&mut self, start: u64, end: u64, result: Option<Evidence>, source: u64) {
        self.times = Some((start, end));
        self.evidence = result;
        self.source = source;
    }

    fn delivery(
        &self,
        update: &Update<'_>,
        exact: Option<Evidence>,
    ) -> Option<(Event, Option<Reading>)> {
        let ticket = self.session.ticket()?;
        let now = update.now;
        let status = match update.completion {
            Outcome::Sent | Outcome::Confirmed => Delivery::Sent,
            Outcome::Read => Delivery::Read,
            Outcome::Uncertain => Delivery::Uncertain,
            _ => Delivery::Blocked,
        };
        let (receipt, mut value) = if let Some(e) = exact {
            if e.operation != ticket.operation {
                return None;
            }
            (
                e.receipt,
                reading(e.sample, e.source, e.started, e.received, now),
            )
        } else {
            let current = update.receiver.and_then(|r| {
                let previous = self.before.as_ref()?;
                if !previous.zone.same_source(&r.zone) {
                    return None;
                }
                sample(&r.zone)
            });
            (now, reading(current, ticket.source, now, now, now))
        };
        if self.session.waking() {
            // A later poll may already have replaced the receiver shown to
            // the write guard. Never pair that guard with an older target.
            let shown = self.before.as_ref().zip(update.receiver);
            if self.source != ticket.source
                || !shown.is_some_and(|(before, current)| {
                    before.zone.same_source(&current.zone)
                        && sample(&current.zone) == value.map(|r| r.level)
                })
            {
                value = None;
            }
        }
        Some((
            Event::Delivered {
                id: ticket.operation,
                status,
                receipt,
            },
            value,
        ))
    }

    fn emit(
        &mut self,
        decision: Decision,
        update: &Update<'_>,
        value: Option<Reading>,
        result: &mut Effects,
        log: &mut Log,
    ) {
        let now = update.now;
        match decision {
            Decision::Confirmed => {
                if let Some(read) = value {
                    log.line(
                        now,
                        format!(
                            "Denon confirmed {:.1} dB, mute {}",
                            f64::from(read.level.half_db) * 0.5,
                            if read.level.muted { "on" } else { "off" }
                        ),
                    );
                }
            }
            Decision::Stop(reason) => {
                log.line(now, message(reason));
                result.stop_turns = true;
            }
            Decision::Read(0) => {
                self.before = update.receiver.cloned();
                log.line(now, "Screen woke. Checking Denon before applying the turn.");
                result.action = Some(Order::Read);
            }
            Decision::Read(attempt) => {
                log.line(
                    now,
                    format!("Denon readback retry {attempt}/2. No write retry."),
                );
                result.action = Some(Order::Read);
            }
            Decision::Write(command) => {
                let (Some(shown), Some(ceiling)) = (update.receiver, update.ceiling) else {
                    return;
                };
                self.before = Some(Arc::clone(shown));
                result.action = Some(match command {
                    Command::Volume(level) => Order::Volume {
                        db: f64::from(level) * 0.5,
                        ceiling,
                    },
                    Command::Mute(muted) => Order::Mute { muted, ceiling },
                });
            }
            Decision::None => {}
        }
    }

    pub fn handle(
        &mut self,
        update: Update<'_>,
        result: &mut Effects,
        log: &mut Log,
        controls: &mut Controls,
    ) -> Decision {
        let now = update.now;
        let exact = self.evidence.take();
        let (event, value) = if update.completion != Outcome::None {
            let Some(response) = self.delivery(&update, exact) else {
                return Decision::None;
            };
            response
        } else if self.due(now) {
            (Event::Tick, None)
        } else {
            let gesture = match update.input {
                Ok(Some(input)) => input,
                Ok(None) => return Decision::None,
                Err(reason) => {
                    log.line(now, message(reason));
                    result.stop_turns = true;
                    return Decision::Stop(reason);
                }
            };
            let (started, received) = self.times.unwrap_or((now, now));
            let level = update.receiver.and_then(|r| sample(&r.zone));
            (
                Event::Gesture(gesture),
                reading(level, self.source, started, received, now),
            )
        };
        let initial = self.session.initial();
        let Ok(Some(step)) =
            self.session
                .step(now, event, value, update.ceiling.and_then(half_db), true)
        else {
            return Decision::None;
        };
        if step.clear_turns {
            controls.cancel_level();
        }
        if matches!(
            event,
            Event::Delivered {
                status: Delivery::Sent,
                ..
            }
        ) && let Some((before, command)) = initial
        {
            match command {
                Command::Volume(level) => log.volume(
                    now,
                    f64::from(before.half_db) * 0.5,
                    f64::from(level) * 0.5,
                    "HTTP",
                ),
                Command::Mute(muted) => log.mute(now, muted, "HTTP"),
            }
        }
        if self.session.operation() == 0 {
            self.before = None;
        }
        self.emit(step.decision, &update, value, result, log);
        step.decision
    }
}
