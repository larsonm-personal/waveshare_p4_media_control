//! Retained display plans for the round panel and the vector preview.
//! LVGL enters only through the fonts and drawing interfaces.
mod picture;
mod presenter;
mod touch;
pub use presenter::*;
pub use puck_policy::gestures::{Edge, Motion, inside};
pub use puck_policy::picture::{Image, Invalid, Operation};
pub use puck_policy::regions::Point;
pub use touch::*;
#[cfg(feature = "graphics")]
pub mod lvgl;
#[cfg(test)]
mod tests;
