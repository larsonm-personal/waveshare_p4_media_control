//! Device job, observation and delivery contracts used by the room.
//! Drivers own their sockets. Only value snapshots cross the queue.
mod queue;
pub use queue::{Check, Driver, Notifications, Runner, Worker};

use crate::{
    live::{Order, Origin, Outcome, volume},
    prelude::*,
};
use media_clients::denon::Reading;
use puck_policy::{
    assistant::Observation,
    level::session::Ticket,
    room::dispatch::Worker as Target,
    routing::{Lane, Pins},
};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering::Acquire},
};

#[derive(Clone, Default)]
pub struct Sample {
    pub value: Json,
    pub keys: Json,
    pub inputs: Json,
    pub sampled: u64,
    pub received: u64,
    pub signal_at: u64,
    pub source: u32,
    pub generation: u32,
    pub heartbeat: bool,
    pub switches: Vec<Observation>,
}
impl Sample {
    pub fn failed(message: &str) -> Self {
        Self {
            value: obj!("error"=>message),
            sampled: now(),
            ..Self::default()
        }
    }
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Op {
    #[default]
    Poll,
    Send,
    Route,
    Guard,
    Pair,
    Inputs,
    Picture,
    Discover,
    Catalog,
    Account,
    Assign,
    StartShield,
    Usb,
}

#[derive(Default, Clone)]
pub struct Pin {
    source: Option<Arc<AtomicU32>>,
    pub seen: u32,
}
impl Pin {
    pub fn new(counter: &Arc<AtomicU32>, seen: u32) -> Self {
        Self {
            source: Some(counter.clone()),
            seen,
        }
    }
    pub fn latest(counter: &Arc<AtomicU32>) -> Self {
        Self::new(counter, counter.load(Acquire))
    }
    pub fn bound(&self) -> bool {
        self.source.is_some()
    }
    fn value(&self) -> u32 {
        self.source.as_ref().map_or(self.seen, |s| s.load(Acquire))
    }
}
/// Keep the generation shown to the user and the counter to recheck just
/// before dispatch together. Each field belongs to one source throughout.
#[derive(Clone, Default)]
pub struct Sources {
    pub receiver: Pin,
    pub tv: Pin,
    pub shield: Pin,
    pub assistant: Pin,
    pub config: Pin,
    pub owner: Pin,
}
impl Sources {
    fn epochs(&self, read: fn(&Pin) -> u32) -> Pins {
        Pins {
            receiver: read(&self.receiver),
            tv: read(&self.tv),
            shield: read(&self.shield),
            assistant: read(&self.assistant),
            config: read(&self.config),
            owner: read(&self.owner),
        }
    }
    pub fn captured(&self) -> Pins {
        self.epochs(|pin| pin.seen)
    }
    pub fn latest(&self) -> Pins {
        self.epochs(Pin::value)
    }
    pub fn current(&self) -> bool {
        self.captured() == self.latest()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reservation {
    #[default]
    Unreserved,
    Press(u64),
    Level(Ticket),
    Direct(u64),
    Light(u64),
    Scene {
        run: u64,
        ticket: u64,
    },
}

/// A new scene supersedes a whole run. One cancelled command must never
/// retire another kind of operation that happens to have the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cancellation {
    Level(u64),
    Direct(u64),
    Light(u64),
    Scene(u64),
}

impl Reservation {
    fn cancellation(self) -> Option<Cancellation> {
        match self {
            Self::Level(t) if t.operation != 0 => Some(Cancellation::Level(t.operation)),
            Self::Direct(n) if n != 0 => Some(Cancellation::Direct(n)),
            Self::Light(n) if n != 0 => Some(Cancellation::Light(n)),
            Self::Scene { run, .. } if run != 0 => Some(Cancellation::Scene(run)),
            _ => None,
        }
    }
}

pub struct Submitted {
    pub order: Order,
    pub receiver: Option<Arc<Reading>>,
    pub shield: Option<u32>,
    pub target: Target,
    pub origin: Origin,
}
impl Submitted {
    pub fn worker(&self) -> &'static str {
        match self.target {
            Target::Denon => "denon",
            Target::Shield => "shield",
            Target::Tv => "tv",
            Target::Assistant => "home_assistant",
        }
    }
}
pub struct Job {
    pub op: Op,
    pub data: Json,
    pub submitted: Option<Box<Submitted>>,
    pub expires: u64,
    pub issued: u64,
    pub reservation: Reservation,
    pub lane: Lane,
    pub handset: bool,
    pub sources: Sources,
    pub approval: u64,
    pub inspect: Option<Box<dyn FnOnce() -> Response + Send>>,
}
impl Default for Job {
    fn default() -> Self {
        Self {
            op: Op::Poll,
            data: Json::Null,
            submitted: None,
            expires: 0,
            issued: 0,
            reservation: Reservation::Unreserved,
            lane: Lane::Remote,
            handset: false,
            sources: Sources::default(),
            approval: 0,
            inspect: None,
        }
    }
}
impl Job {
    pub fn new(op: Op, data: Json) -> Self {
        Self {
            op,
            data,
            ..Self::default()
        }
    }
    pub fn expired(&self, at: u64) -> bool {
        self.expires != 0 && at >= self.expires
    }
    pub fn order(&self) -> Option<&Order> {
        self.submitted.as_ref().map(|s| &s.order)
    }
}
pub struct Response {
    pub delivery: Outcome,
    pub error: String,
    pub value: Json,
    pub save: Option<Json>,
    pub commit: Option<Box<dyn FnOnce() -> Result<()> + Send>>,
    pub evidence: volume::Evidence,
}
impl Default for Response {
    fn default() -> Self {
        Self {
            delivery: Outcome::Blocked,
            error: String::new(),
            value: Json::object(),
            save: None,
            commit: None,
            evidence: volume::Evidence::default(),
        }
    }
}
impl Response {
    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            error: message.into(),
            ..Self::default()
        }
    }
    pub fn status(delivery: Outcome) -> Self {
        Self {
            delivery,
            ..Self::default()
        }
    }
    pub fn data(value: Json) -> Self {
        Self {
            value,
            ..Self::default()
        }
    }
    pub fn paired(profile: Json) -> Self {
        Self {
            save: Some(profile),
            ..Self::default()
        }
    }
}
pub struct Completion {
    pub job: Job,
    pub response: Response,
}
