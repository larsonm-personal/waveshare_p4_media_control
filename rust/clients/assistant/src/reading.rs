//! A successful state read owns bounded display fields. A service response
//! cannot produce a state, even when Home Assistant sends back a 200.
use super::{Outcome, Schedule};
use bounded_json::{Kind, Value};
use home_observer::Failure;
use json_values::Packet;
use media_transport::http;
use std::fmt;

#[derive(Clone, Debug)]
pub struct Media {
    pub position: u64,
    pub duration: u64,
    pub updated_at: String,
}
#[derive(Clone, Debug)]
pub struct State {
    pub state: String,
    pub source: String,
    pub sound_mode: String,
    pub title: String,
    pub volume: Option<f64>,
    pub muted: Option<bool>,
    pub media: Option<Media>,
}

pub type Reading = Result<State, RequestError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestError {
    Response(Failure),
    Transport(http::Error),
    Entity(&'static str),
    Session(&'static str),
    Expired,
}

/// Recovery scope shared by state reads and explicit service calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestIssue {
    Access,
    Setup,
    Certificate,
    RateLimit,
    Transport,
    Missing,
    Transient,
}

impl RequestError {
    pub fn issue(self) -> RequestIssue {
        use http::Error;
        match self {
            Self::Response(Failure::Http(401 | 403)) => RequestIssue::Access,
            Self::Response(Failure::Http(429)) => RequestIssue::RateLimit,
            Self::Response(Failure::Http(408))
            | Self::Expired
            | Self::Transport(Error::Timeout | Error::Offline | Error::Truncated) => {
                RequestIssue::Transport
            }
            Self::Transport(Error::Certificate) => RequestIssue::Certificate,
            Self::Entity(_)
            | Self::Transport(Error::Large)
            | Self::Response(Failure::Http(404) | Failure::WrongEntity) => RequestIssue::Missing,
            Self::Transport(Error::Cancelled)
            | Self::Response(Failure::Invalid | Failure::Http(500..)) => RequestIssue::Transient,
            Self::Response(Failure::Http(_))
            | Self::Session(_)
            | Self::Transport(Error::Invalid) => RequestIssue::Setup,
        }
    }
    pub fn outcome(self) -> Outcome {
        use http::Error;
        match self {
            Self::Response(failure) => failure.outcome(),
            Self::Entity(_) | Self::Transport(Error::Cancelled | Error::Large) => {
                Outcome::StopEntity
            }
            Self::Session(_) | Self::Transport(Error::Certificate | Error::Invalid) => {
                Outcome::StopSession
            }
            Self::Expired | Self::Transport(Error::Timeout | Error::Offline | Error::Truncated) => {
                Outcome::Retry
            }
        }
    }
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use http::Error;
        f.write_str(match self {
            Self::Entity(reason) | Self::Session(reason) => reason,
            Self::Expired => "Reading expired",
            Self::Response(Failure::Http(status)) => return write!(f, "HTTP {status}"),
            Self::Response(Failure::Invalid) => "Invalid response",
            Self::Response(Failure::WrongEntity) => "Wrong entity",
            Self::Transport(Error::Cancelled) => "Command not sent",
            Self::Transport(Error::Large) => "Large response",
            Self::Transport(Error::Certificate) => "Check certificate",
            Self::Transport(Error::Timeout) => "Timed out",
            Self::Transport(Error::Invalid) => "Invalid request",
            Self::Transport(Error::Offline | Error::Truncated) => "No complete HA response",
        })
    }
}

impl std::error::Error for RequestError {}

fn display(text: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    home_observer::sanitize(&mut bytes);
    String::from_utf8(bytes).expect("Replacing control bytes with spaces preserves UTF-8")
}

#[derive(Clone, Copy)]
struct Fields<'a>(Value<'a>);
impl<'a> home_observer::Object<'a> for Fields<'a> {
    fn object(self, key: &str) -> Result<Option<Self>, home_observer::Failure> {
        match self.0.get(key) {
            None => Ok(None),
            Some(v) if v.kind() == Kind::Object => Ok(Some(Fields(v))),
            _ => Err(home_observer::Failure::Invalid),
        }
    }
    fn text(self, key: &str) -> Option<&'a str> {
        self.0.get(key)?.text()
    }
    fn number(self, key: &str) -> Option<f64> {
        self.0.get(key)?.real()
    }
    fn boolean(self, key: &str) -> Option<bool> {
        self.0.get(key)?.as_bool()
    }
}

pub fn decode(id: &str, status: u32, body: impl AsRef<[u8]>) -> Reading {
    let data = body.as_ref();
    let mut doc = Packet::default();
    let s = home_observer::decode(id, status, || {
        if data.len() > 256 * 1024 {
            return None;
        }
        doc.read(data)
            .filter(|d| d.kind() == Kind::Object)
            .map(Fields)
    })
    .map_err(RequestError::Response)?;
    Ok(State {
        state: display(s.state),
        source: display(s.source),
        title: display(s.title),
        sound_mode: display(s.sound_mode),
        volume: s.volume,
        muted: s.muted,
        media: s.media.map(|v| Media {
            position: v.position_ms,
            duration: v.duration_ms,
            updated_at: display(v.updated_at),
        }),
    })
}

#[derive(Clone)]
pub struct Entity {
    pub id: String,
    pub timer: Schedule,
    last: Option<Reading>,
}

impl Entity {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            timer: Schedule::default(),
            last: None,
        }
    }

    pub fn record(&mut self, reply: Reading, started: u64, now: u64) {
        let outcome = match &reply {
            Ok(_) => Outcome::Ok,
            Err(error) => error.outcome(),
        };
        let update = self.timer.record(outcome, started, now);
        self.last = Some(if update.expired {
            Err(RequestError::Expired)
        } else {
            reply
        });
    }

    pub fn current(&self, now: u64) -> Option<&State> {
        if !self.timer.current(now) {
            return None;
        }
        self.last.as_ref()?.as_ref().ok()
    }

    pub fn error(&self) -> Option<RequestError> {
        match self.last {
            Some(Err(error)) => Some(error),
            _ => None,
        }
    }

    pub fn retry(&mut self) {
        if self.timer.retry() {
            self.last = None;
        }
    }
}
