//! Device-hosted administration and the on-puck approval surface.
mod theme;
pub use theme::Style;
mod access;
pub use access::*;

#[cfg(target_os = "espidf")]
pub mod sdk;
#[cfg(all(target_os = "espidf", any(feature = "board", feature = "live")))]
pub mod web;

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
pub type Answer<T = media_clients::value::Json> = std::result::Result<T, Problem>;
