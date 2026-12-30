//! Adapters for the shared off-screen and demonstration dial.
use puck_dial::Dial;
use puck_dial::model::{Face, Key};
impl Dial for crate::Monitor {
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
#[cfg(feature = "step")]
impl Dial for crate::step::Step {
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
