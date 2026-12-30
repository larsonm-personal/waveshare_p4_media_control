//! Adapters for the shared off-screen and demonstration dial.
use crate::sim;
pub use puck_panel::lvgl::{Dial, Display};
use puck_policy::model::{Face, Key};
impl Dial for sim::Dial {
    fn face(&self) -> &Face {
        &self.face
    }
    fn press(&mut self, k: Key, now: u64) {
        self.press(k, now);
    }
    fn turn(&mut self, steps: i32, now: u64) -> bool {
        self.turn(steps, now)
    }
    fn scroll(&mut self, pixels: i32, now: u64) {
        self.scroll(pixels, now);
    }
}
#[cfg(any(feature = "fixtures", feature = "hid-demo"))]
impl Dial for sim::hid::Panel {
    fn face(&self) -> &Face {
        &self.face
    }
    fn press(&mut self, k: Key, now: u64) {
        self.press(k, now);
    }
    fn turn(&mut self, steps: i32, now: u64) -> bool {
        self.turn(steps, now)
    }
}

impl Dial for crate::receiver::Monitor {
    fn face(&self) -> &Face {
        &self.face
    }
    fn press(&mut self, k: Key, now: u64) {
        self.press(k, now);
    }
    fn turn(&mut self, steps: i32, now: u64) -> bool {
        self.turn(steps, now)
    }
    fn scroll(&mut self, pixels: i32, now: u64) {
        self.scroll(pixels, now);
    }
}
impl Dial for crate::receiver::step::Step {
    fn face(&self) -> &Face {
        &self.face
    }
    fn press(&mut self, k: Key, now: u64) {
        self.press(k, now);
    }
    fn turn(&mut self, steps: i32, now: u64) -> bool {
        self.turn(steps, now)
    }
}
