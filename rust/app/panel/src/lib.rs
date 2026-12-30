//! Retained display plans for the round panel and the vector preview.
//! LVGL enters only through the fonts and drawing interfaces.
#![warn(clippy::undocumented_unsafe_blocks)]
#[forbid(unsafe_code)]
mod pages;
pub use pages::glyphs;
#[forbid(unsafe_code)]
pub mod picture;
mod presenter;
mod storage;
mod touch;
pub use picture::{Image, Invalid, Operation};
pub use presenter::*;
pub use puck_dial::gestures::{Edge, Motion, inside};
pub use puck_dial::regions::Point;
pub use touch::*;
#[cfg(feature = "graphics")]
pub mod lvgl;
#[cfg(test)]
mod tests;
