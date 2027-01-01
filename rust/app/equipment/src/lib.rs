//! Device job, observation and delivery contracts used by the room.
//! Drivers own their sockets. Only value snapshots cross the queue.
#![forbid(unsafe_code)]

pub mod drivers;
pub mod enrollment;
pub mod guide;
mod operation;
pub mod setup;
pub use operation::{Completed, Completion, Op, Reply, Response, ShieldAttempt};
mod projection;
pub use projection::{DeviceReports, RouteLog, ScreenMark, availability};
mod guard;
pub use guard::PowerGuard;
mod sample;
pub use sample::{AssistantSample, Sample, Snapshot};
mod receiver;
pub mod recovery;
pub use receiver::{ReceiverPoll, ReceiverSample};
mod discovery;
mod queue;
mod reports;
pub use discovery::{Candidate, CandidateLabel, Candidates, Discoveries};
pub use queue::{Check, Driver, Notifications, Runner, Worker};
pub use reports::scene_inputs;

use denon_client::Reading;
use puck_policy::{
    level::session::Ticket,
    room::dispatch::Worker as Target,
    routing::{Lane, Pins},
};
use puck_profiles::{Endpoint, Pairing, Subscription};
use puck_room::device::{Order, Origin};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering::Acquire},
};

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
    pub power: PowerGuard,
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
        self.captured() == self.latest() && self.power.current()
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

/// The device state the user saw when choosing this action. Routed
/// commands keep this evidence through their receiver preflight.
pub enum Shown {
    None,
    Receiver(Arc<Reading>),
    Shield(u32),
    /// The payload travels only with this one routed job. The public
    /// order and feedback carry a constant label, never the actual draft.
    ShieldText {
        revision: u32,
        version: u32,
        text: puck_profiles::Secret<String>,
    },
}

pub struct Submitted {
    pub order: Order,
    pub shown: Shown,
    pub target: Target,
    pub origin: Origin,
}

pub struct Job {
    pub op: Op,
    pub submitted: Option<Box<Submitted>>,
    pub expires: u64,
    pub issued: u64,
    pub reservation: Reservation,
    pub lane: Lane,
    pub handset: bool,
    pub sources: Sources,
    pub approval: u64,
}
impl Default for Job {
    fn default() -> Self {
        Self {
            op: Op::Poll,
            submitted: None,
            expires: 0,
            issued: 0,
            reservation: Reservation::Unreserved,
            lane: Lane::Remote,
            handset: false,
            sources: Sources::default(),
            approval: 0,
        }
    }
}
impl Job {
    pub fn new(op: Op) -> Self {
        Self {
            op,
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

mod prelude {
    pub use json_values::{Json, JsonExt, json};
    pub use std::collections::BTreeMap;
    pub type Result<T> = std::result::Result<T, String>;
}
