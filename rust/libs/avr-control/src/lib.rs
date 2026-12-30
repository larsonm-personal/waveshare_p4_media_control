#![no_std]
#![forbid(unsafe_code)]
//! Commands, observation units and confirmation for Denon main zones.
//! No XML parser, transportation, clock, credentials or target selection.

mod command;
mod reading;
pub use command::*;
pub use reading::*;
