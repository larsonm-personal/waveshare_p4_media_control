//! Encrypted IR history reads. The fixture is only for offline trials.
#![forbid(unsafe_code)]
#[cfg(feature = "fixture")]
pub mod fixture;
mod history;
pub mod link;
pub mod receive;
#[cfg(feature = "fixture")]
pub mod responder;
