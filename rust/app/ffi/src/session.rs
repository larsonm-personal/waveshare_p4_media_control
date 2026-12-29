use super::abi::*;
#[cfg(feature = "device")]
use puck_policy::level::{Command, Control, Decision, Delivery, Input, Level, Reading, Stop};

// Mutually exclusive so the demonstration does not increase device storage.
#[derive(Clone, Copy)]
pub(super) enum Volume {
    #[cfg(feature = "device")]
    Live(Control),
    #[cfg(not(feature = "device"))]
    NoReceiver,
    Demo(puck_policy::rehearsal::Encoder),
    Trial(puck_policy::trial::Trial),
}

#[repr(C)]
pub(super) struct State {
    cookie: u64,
    pub control: Volume,
    next: u64,
    outstanding: u64,
    origin: u64,
    #[cfg(feature = "device")]
    pub approvals: puck_policy::approval::Review,
    #[cfg(feature = "device")]
    pub diagnostics: puck_policy::monitor::Diagnostics,
    pub assistant: u64,
    pub assistant_at: u64,
    pub now: u64,
    pub menu: puck_policy::menu::Session,
    pub shortcut: puck_policy::shortcuts::Editor,
    pub viewer: puck_policy::viewer::Panel,
    pub contact: puck_policy::gestures::Contact,
    pub presses: puck_policy::routing::Presses,
    pub direct: puck_policy::direct::Direct,
    pub scene: puck_policy::scene::Sequence,
    pub run: u64,
    pub picture: u64,
    pub asset: u32,
    pub mode: u32,
    reading: bool,
}

#[cfg(feature = "device")]
fn reason(why: Stop) -> u32 {
    match why {
        Stop::LimitMissing => PK_REASON_LIMIT_MISSING,
        Stop::Unavailable => PK_REASON_UNAVAILABLE,
        Stop::Limit => PK_REASON_LIMIT,
        Stop::Blocked => PK_REASON_BLOCKED,
        Stop::Uncertain => PK_REASON_UNCERTAIN,
        Stop::Source => PK_REASON_SOURCE,
        Stop::Expired => PK_REASON_EXPIRED,
        Stop::Unchanged => PK_REASON_UNCHANGED,
        Stop::External => PK_REASON_EXTERNAL,
        Stop::Busy => PK_REASON_BUSY,
    }
}

#[cfg(feature = "device")]
impl PkBatch {
    fn observation(&self) -> Result<Option<Reading>, u32> {
        if self.flags & !(PK_FLAG_LEVEL | PK_FLAG_MUTE | PK_FLAG_CEILING) != 0
            || (self.flags & PK_FLAG_CEILING != 0 && !(-160..=36).contains(&self.ceiling))
            || (self.flags & PK_FLAG_CEILING == 0 && self.ceiling != 0)
            || self.receipt_ms > self.now_ms
            || self.started_ms > self.received_ms
            || self.received_ms > self.now_ms
            || (self.kind != PK_EVENT_TURN && self.steps != 0)
        {
            return Err(PK_STATUS_INVALID);
        }
        if self.flags & PK_FLAG_LEVEL == 0 {
            if self.flags & PK_FLAG_MUTE != 0
                || self.source != 0
                || self.level != 0
                || self.started_ms != 0
                || self.received_ms != 0
            {
                return Err(PK_STATUS_INVALID);
            }
            return Ok(None);
        }
        if self.source == 0 || !(-160..=36).contains(&self.level) {
            return Err(PK_STATUS_INVALID);
        }
        Ok(Some(Reading {
            level: Level {
                half_db: self.level,
                muted: self.flags & PK_FLAG_MUTE != 0,
            },
            source: self.source,
            started: self.started_ms,
        }))
    }
}

impl State {
    pub fn new(mode: u32) -> Self {
        Self {
            cookie: PK_FINGERPRINT,
            mode,
            control: if mode == PK_MODE_DEMO {
                Volume::Demo(Default::default())
            } else if mode == PK_MODE_TRIAL {
                Volume::Trial(Default::default())
            } else {
                #[cfg(feature = "device")]
                {
                    Volume::Live(Control::default())
                }
                #[cfg(not(feature = "device"))]
                {
                    Volume::NoReceiver
                }
            },
            next: 1,
            outstanding: 0,
            origin: 0,
            #[cfg(feature = "device")]
            approvals: Default::default(),
            #[cfg(feature = "device")]
            diagnostics: Default::default(),
            assistant: 0,
            assistant_at: 0,
            now: 0,
            scene: Default::default(),
            run: 0,
            picture: 0,
            asset: 0,
            direct: Default::default(),
            menu: Default::default(),
            shortcut: Default::default(),
            viewer: Default::default(),
            contact: Default::default(),
            presses: Default::default(),
            reading: false,
        }
    }

    #[cfg(feature = "device")]
    pub fn apply(&mut self, b: &PkBatch) -> Result<PkReply, u32> {
        if b.now_ms < self.now || b.capacity > 1 {
            return Err(PK_STATUS_INVALID);
        }
        let sample = b.observation()?;
        let ceiling = (b.flags & PK_FLAG_CEILING != 0).then_some(b.ceiling);
        let delivery = match b.kind {
            PK_EVENT_TURN | PK_EVENT_TOGGLE | PK_EVENT_RESET | PK_EVENT_TICK => None,
            PK_EVENT_BLOCKED => Some(Delivery::Blocked),
            PK_EVENT_UNCERTAIN => Some(Delivery::Uncertain),
            PK_EVENT_SENT => Some(Delivery::Sent),
            PK_EVENT_READ => Some(Delivery::Read),
            _ => return Err(PK_STATUS_INVALID),
        };
        // Stage a small value copy. Capacity failure must not consume an input,
        // operation ID, retry, timer or completion.
        let Volume::Live(mut control) = self.control else {
            return Err(PK_STATUS_UNAVAILABLE);
        };
        let mut result = PkReply {
            reason: PK_REASON_NONE,
            ..PkReply::default()
        };
        let decision = if let Some(status) = delivery {
            if b.operation == 0 {
                return Err(PK_STATUS_INVALID);
            }
            if b.operation != self.outstanding {
                return Ok(result);
            }
            if (status == Delivery::Read && !self.reading)
                || (status == Delivery::Sent && self.reading)
            {
                return Err(PK_STATUS_INVALID);
            }
            // A receipt can outlive the poll that happened to be displayed. Only a
            // read started after that receipt can supply level evidence.
            if sample.is_some_and(|value| value.started < b.receipt_ms) {
                return Err(PK_STATUS_INVALID);
            }
            control.finish(status, sample, ceiling, b.now_ms)
        } else {
            if b.operation != 0 || b.receipt_ms != 0 {
                return Err(PK_STATUS_INVALID);
            }
            match b.kind {
                PK_EVENT_TURN => control.request(Input::Turn(b.steps), sample, ceiling, b.now_ms),
                PK_EVENT_TOGGLE => control.request(Input::ToggleMute, sample, ceiling, b.now_ms),
                _ => {
                    if b.flags != 0 {
                        return Err(PK_STATUS_INVALID);
                    }
                    if b.kind == PK_EVENT_RESET
                        || control.deadline().is_some_and(|time| b.now_ms >= time)
                    {
                        if control.waiting() {
                            result.effect = PK_EFFECT_REVOKE;
                            result.ticket.operation = self.outstanding;
                            result.ticket.source = self.origin;
                        }
                        control = Control::default();
                        if b.kind == PK_EVENT_TICK {
                            result.reason = PK_REASON_EXPIRED;
                        }
                    }
                    Decision::None
                }
            }
        };
        match decision {
            Decision::None => {}
            Decision::Stop(why) => result.reason = reason(why),
            Decision::Confirmed => result.reason = PK_REASON_CONFIRMED,
            Decision::Read(attempt) => {
                result.effect = PK_EFFECT_READ;
                result.attempt = u32::from(attempt);
            }
            Decision::Write(Command::Volume(level)) => {
                result.effect = PK_EFFECT_SET_VOLUME;
                result.value = level;
            }
            Decision::Write(Command::Mute(muted)) => {
                result.effect = PK_EFFECT_SET_MUTE;
                result.value = i32::from(muted);
            }
        }
        if !matches!(result.effect, PK_EFFECT_NONE | PK_EFFECT_REVOKE) {
            if b.capacity == 0 || self.next == u64::MAX {
                return Err(PK_STATUS_CAPACITY);
            }
            result.ticket = PkTicket {
                operation: self.next,
                source: if self.outstanding == 0 {
                    b.source
                } else {
                    self.origin
                },
                deadline_ms: control.deadline().ok_or(PK_STATUS_INVALID)?,
            };
            self.next += 1;
            self.outstanding = result.ticket.operation;
            self.origin = result.ticket.source;
            self.reading = result.effect == PK_EFFECT_READ;
        } else if !control.waiting() {
            self.outstanding = 0;
            self.origin = 0;
        }
        self.control = Volume::Live(control);
        self.now = b.now_ms;
        Ok(result)
    }
}
