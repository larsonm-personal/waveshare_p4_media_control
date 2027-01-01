//! Operations and replies that cross the device worker queue. Pairing
//! credentials travel with the operation that consumes them. Only a
//! completed public browser response is allowed to contain arbitrary JSON.
use super::{Discoveries, Endpoint, Job, Pairing, enrollment, setup::Purpose};
use crate::prelude::*;
use denon_client::InputInfo;
use player_clients::webos::Picture;
use puck_policy::approval::BrowserId;
use puck_profiles::Secret;
use puck_room::device::{Outcome, volume};
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq)]
pub struct ShieldAttempt {
    pub configuration: u64,
    pub owner: BrowserId,
    pub host: String,
    pub attempt: String,
}

#[derive(Default)]
pub enum Op {
    #[default]
    Poll,
    Send,
    Route,
    Guard,
    PairDenon {
        host: String,
        model: String,
    },
    PairTv(String),
    StartShield(Arc<ShieldAttempt>),
    PairShield {
        request: Box<ShieldAttempt>,
        code: Secret<String>,
    },
    Inputs,
    Picture(String),
    Discover(Option<Endpoint>),
    Catalog(Option<String>),
    Enroll(Box<enrollment::Request>),
}

pub enum Reply {
    Empty,
    Public(Json),
    Inputs(Vec<InputInfo>),
    Picture(Box<Picture>),
    Found(Box<Discoveries>),
    Paired(Box<Pairing>),
    Account(Box<enrollment::Change>),
}

pub struct Response {
    pub delivery: Outcome,
    pub result: Result<Reply>,
    pub evidence: volume::Evidence,
}
impl Default for Response {
    fn default() -> Self {
        Self {
            delivery: Outcome::Blocked,
            result: Ok(Reply::Empty),
            evidence: volume::Evidence::default(),
        }
    }
}
impl Response {
    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            result: Err(message.into()),
            ..Self::default()
        }
    }
    pub fn status(delivery: Outcome) -> Self {
        Self {
            delivery,
            ..Self::default()
        }
    }
    pub fn reply(value: Reply) -> Self {
        Self {
            result: Ok(value),
            ..Self::default()
        }
    }
    pub fn public(value: Json) -> Self {
        Self::reply(Reply::Public(value))
    }
    pub fn paired(profile: Pairing) -> Self {
        Self::reply(Reply::Paired(Box::new(profile)))
    }
}

/// A guard or route may continue on another device. A setup request ends
/// here. Drop its PIN, token and files before the result enters the queue.
pub enum Completed {
    Guard(Job),
    Route(Job),
    Send(Job),
    Setup { purpose: Purpose, approval: u64 },
}

impl Completed {
    pub(crate) fn finish(job: Job) -> Option<Self> {
        Some(match job.op {
            Op::Poll => return None,
            Op::Send => Self::Send(job),
            Op::Guard => Self::Guard(job),
            Op::Route => Self::Route(job),
            _ => Self::Setup {
                purpose: Purpose::for_job(&job)?,
                approval: job.approval,
            },
        })
    }
}

pub struct Completion {
    pub request: Completed,
    pub response: Response,
}
