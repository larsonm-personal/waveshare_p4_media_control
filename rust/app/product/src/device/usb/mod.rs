//! SDK mount ownership and the cable link. File edits live in puck-storage.
#[cfg(target_os = "espidf")]
mod volume;
#[cfg(target_os = "espidf")]
pub use volume::Volume;
#[cfg(any(all(target_os = "espidf", feature = "board"), test))]
pub mod link;
#[cfg(target_os = "espidf")]
mod sdk;
