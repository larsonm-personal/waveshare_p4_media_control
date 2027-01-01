//! Standalone component checks with only the dependencies of the selected probe.
#![warn(clippy::undocumented_unsafe_blocks)]
#[cfg(all(feature = "bluedroid", target_os = "espidf"))]
mod bluedroid;
#[cfg(all(feature = "hid", target_os = "espidf"))]
mod hid;
#[cfg(feature = "ir-pack")]
pub mod ir;
#[cfg(all(feature = "receiver", target_os = "espidf"))]
mod receiver;
