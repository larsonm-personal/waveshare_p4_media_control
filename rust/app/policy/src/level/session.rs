//! Operation identities and readbacks are part of live volume policy.
//! Transport adapters translate physical units and retain the native proof.
use super::{Control, Decision, Delivery, Input, Reading, Stop};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Gesture(Input),
    Delivered {
        id: u64,
        status: Delivery,
        receipt: u64,
    },
    Tick,
    Reset,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ticket {
    pub operation: u64,
    pub source: u64,
    pub deadline: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transition {
    pub decision: Decision,
    pub ticket: Ticket,
    pub revoke: bool,
    pub clear_turns: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Invalid,
    Capacity,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Session {
    control: Control,
    // IDs outlive a reset. With one worker slot only the latest ID can
    // be live, and only while the dial has a pending goal.
    issued: u64,
}

impl Ticket {
    fn pending(control: &Control, operation: u64) -> Option<Self> {
        let pending = control.pending.as_ref()?;
        Some(Self {
            operation,
            source: pending.initial.source,
            deadline: control.deadline()?,
        })
    }
}

impl Session {
    pub(crate) fn issuing(&self) -> Option<Decision> {
        let p = self.control.pending?;
        Some(match p.command {
            Some(command) if p.retries == 0 => Decision::Write(command),
            _ => Decision::Read(p.retries),
        })
    }

    pub fn waking(&self) -> bool {
        self.control.pending.is_some_and(|p| p.command.is_none())
    }

    /// Merge movement into a wake read without creating another job.
    /// A reversal to zero cancels the outstanding gesture.
    pub fn adjust_wake(&mut self, steps: i32, now: u64) -> bool {
        let Some(p) = self
            .control
            .pending
            .as_mut()
            .filter(|p| p.command.is_none())
        else {
            return false;
        };
        p.dial.turn(steps, now);
        p.dial.wake_delta() != Some(0)
    }

    pub fn operation(&self) -> u64 {
        if self.control.waiting() {
            self.issued
        } else {
            0
        }
    }

    /// Only the pending goal can authorize a write or a readback. The
    /// issued id survives cancellation but cannot be used again.
    pub fn ticket(&self) -> Option<Ticket> {
        Ticket::pending(&self.control, self.issued)
    }

    pub fn initial(&self) -> Option<(super::Level, super::Command)> {
        self.control.initial()
    }

    pub fn deadline(&self) -> Option<u64> {
        self.control.deadline()
    }

    // No allocation and no partial acceptance. An old receipt returns None
    // so a delayed worker cannot even advance the shared clock.
    pub fn step(
        &mut self,
        now: u64,
        event: Event,
        sample: Option<Reading>,
        ceiling: Option<i32>,
        can_issue: bool,
    ) -> Result<Option<Transition>, Failure> {
        let mut control = self.control;
        let mut ticket = Ticket::default();
        let mut revoke = false;
        let decision = match event {
            Event::Gesture(input) => control.request(input, sample, ceiling, now),
            Event::Delivered {
                id,
                status,
                receipt,
            } => {
                if id == 0 || receipt > now {
                    return Err(Failure::Invalid);
                }
                if id != self.operation() {
                    return Ok(None);
                }
                let reading = matches!(self.issuing(), Some(Decision::Read(_)));
                if (status == Delivery::Read && !reading)
                    || (status == Delivery::Sent && reading)
                    || sample.is_some_and(|value| value.started < receipt)
                {
                    return Err(Failure::Invalid);
                }
                control.finish(status, sample, ceiling, now)
            }
            Event::Reset | Event::Tick => {
                if let Some(p) = control.pending
                    && (event == Event::Reset || control.deadline().is_some_and(|end| now >= end))
                {
                    ticket.operation = self.issued;
                    ticket.source = p.initial.source;
                    revoke = true;
                    control = Control::default();
                }
                if event == Event::Tick && revoke {
                    Decision::Stop(Stop::Expired)
                } else {
                    Decision::None
                }
            }
        };
        if matches!(decision, Decision::Write(_) | Decision::Read(_)) {
            if !can_issue || self.issued >= u64::MAX - 1 {
                return Err(Failure::Capacity);
            }
            ticket = Ticket::pending(&control, self.issued + 1).ok_or(Failure::Invalid)?;
            self.issued = ticket.operation;
        }
        // Revocation stops the worker. A younger detent can still be waiting
        // in the dial and must not run against an unconfirmed level.
        let clear_turns = event == Event::Reset || matches!(decision, Decision::Stop(_));
        self.control = control;
        Ok(Some(Transition {
            decision,
            ticket,
            revoke,
            clear_turns,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{Command, Level};

    const TURN: Event = Event::Gesture(Input::Turn(-1));
    fn reading(started: u64) -> Option<Reading> {
        Some(Reading {
            level: Level {
                half_db: -80,
                muted: false,
            },
            source: 17,
            started,
        })
    }
    fn ack(id: u64, status: Delivery, receipt: u64) -> Event {
        Event::Delivered {
            id,
            status,
            receipt,
        }
    }

    #[test]
    fn capacity_does_not_accept_a_write_or_spend_a_read() {
        let mut s = Session::default();
        let apply = |s: &mut Session, space| s.step(100, TURN, reading(90), Some(-60), space);
        assert_eq!(apply(&mut s, false), Err(Failure::Capacity));
        assert_eq!((s.operation(), s.deadline()), (0, None));
        let write = apply(&mut s, true).unwrap().unwrap();
        assert_eq!(write.decision, Decision::Write(Command::Volume(-81)));
        assert_eq!(
            write.ticket,
            Ticket {
                operation: 1,
                source: 17,
                deadline: 1300
            }
        );
        assert_eq!(s.ticket(), Some(write.ticket));
        let request = ack(1, Delivery::Sent, 120);
        assert_eq!(
            s.step(150, request, reading(119), Some(-60), true),
            Err(Failure::Invalid)
        );
        assert_eq!(
            s.step(150, request, reading(120), Some(-60), false),
            Err(Failure::Capacity)
        );
        let read = s
            .step(150, request, reading(120), Some(-60), true)
            .unwrap()
            .unwrap();
        assert_eq!(read.decision, Decision::Read(1));
        assert_eq!(
            read.ticket,
            Ticket {
                operation: 2,
                ..write.ticket
            }
        );
        assert_eq!(s.ticket(), Some(read.ticket));
        assert_eq!(s.step(200, request, None, None, true), Ok(None));
        assert_eq!(
            s.step(
                200,
                ack(2, Delivery::Sent, 180),
                reading(190),
                Some(-60),
                true
            ),
            Err(Failure::Invalid)
        );
        let end = s
            .step(1300, Event::Tick, None, None, false)
            .unwrap()
            .unwrap();
        assert!(end.revoke && end.clear_turns);
        assert_eq!(end.decision, Decision::Stop(Stop::Expired));
        assert_eq!(end.ticket.operation, 2);
        assert_eq!(end.ticket.source, 17);
        assert!(
            !s.step(1300, Event::Tick, None, None, false)
                .unwrap()
                .unwrap()
                .revoke
        );
    }

    #[test]
    fn reset_retires_a_grant_without_reusing_it() {
        let mut s = Session::default();
        let send = |s: &mut Session| {
            s.step(10, TURN, reading(10), Some(-60), true)
                .unwrap()
                .unwrap()
        };
        let first = send(&mut s);
        let reset = s
            .step(10, Event::Reset, None, None, false)
            .unwrap()
            .unwrap();
        assert!(reset.revoke && reset.clear_turns);
        let second = send(&mut s);
        assert_ne!(first.ticket.operation, second.ticket.operation);
        let stale = ack(first.ticket.operation, Delivery::Uncertain, 10);
        assert_eq!(s.step(11, stale, None, None, false), Ok(None));
        assert_eq!(s.operation(), second.ticket.operation);
        let lost = ack(second.ticket.operation, Delivery::Uncertain, 10);
        let end = s.step(11, lost, None, None, false).unwrap().unwrap();
        assert!(end.clear_turns && !end.revoke);
        assert_eq!(end.decision, Decision::Stop(Stop::Uncertain));
        assert_eq!(s.operation(), 0);
    }
}
