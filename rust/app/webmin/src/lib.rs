//! Webmin's HTTP-independent policy. The caller checks the live lease,
//! supplies credentials, time and session entropy, and handles authorized work.
#![forbid(unsafe_code)]

mod access;
mod etag;
pub mod inbox;
mod route;
mod session;
mod theme;

pub use access::{LoginLimit, Window};
pub use puck_policy::approval::BrowserId;
pub use route::{Account, Command, IMAGE_BLOCK, Incoming, Inspect, Operation, Post, Setup, Work};
pub use session::{Authority, Decision, Sessions, Ticket};
pub use theme::Style;

#[derive(Debug, PartialEq, Eq)]
pub struct Problem {
    pub message: String,
    pub status: u16,
}
impl Problem {
    pub fn new(message: impl Into<String>, status: u16) -> Self {
        Self {
            message: message.into(),
            status,
        }
    }
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(message, 409)
    }
}
impl From<String> for Problem {
    fn from(message: String) -> Self {
        Self::new(message, 400)
    }
}
impl From<&str> for Problem {
    fn from(message: &str) -> Self {
        Self::new(message, 400)
    }
}
pub type Answer<T = json_values::Json> = std::result::Result<T, Problem>;
