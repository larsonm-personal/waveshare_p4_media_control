//! One device-owned update regardless of transport. Inspection checks the
//! fixed prefix. The target must authenticate the complete staged app before
//! switching the boot partition. Nothing in this crate selects an SDK.
#![forbid(unsafe_code)]

mod drive;
mod identity;
pub mod stick;
mod stream;
pub mod wire;
pub use identity::{Change, Identity, Offer, PREFIX, Review, Source};
pub use stream::{ImageDigest, Target, Writer};
pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boot {
    Checking,
    Confirm,
    Rollback,
}
pub fn check_boot(ms: u64, refreshed: bool, loaded: bool, input: bool) -> Boot {
    if ms >= 2500 && refreshed && loaded && input {
        Boot::Confirm
    } else if ms >= 8000 {
        Boot::Rollback
    } else {
        Boot::Checking
    }
}
