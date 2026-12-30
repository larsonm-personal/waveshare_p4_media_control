#![no_std]
#![forbid(unsafe_code)]
//! Commands, observation units and confirmation for Denon main zones.
//! No XML parser, transportation, clock, credentials or target selection.

mod command;
mod reading;
pub use command::*;
pub use reading::*;

#[cfg(feature = "alloc")]
extern crate alloc;
/// Owned snapshots for queues and caches. The command and confirmation
/// logic still runs on the allocation-free views.
#[cfg(feature = "alloc")]
pub mod owned;
