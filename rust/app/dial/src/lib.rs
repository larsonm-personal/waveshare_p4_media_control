//! Visible state and input for a round dial. No renderer, equipment or
//! serialized configuration is needed to navigate a page.
#![forbid(unsafe_code)]

pub mod gestures;
pub mod menu;
pub mod model;
pub use touch_regions as regions;

use model::{Face, Key};

/// A front panel and the input it accepts at the supplied monotonic time.
pub trait Dial {
    fn face(&self) -> &Face;
    fn press(&mut self, key: Key, now: u64);
    fn turn(&mut self, steps: i32, now: u64) -> bool;
    fn scroll(&mut self, _pixels: i32, _now: u64) {}
}
