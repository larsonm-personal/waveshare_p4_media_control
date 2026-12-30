//! The simulator can drive any presentation of the shared Face.
use puck_dial::{
    Dial,
    model::{Face, Key},
};
impl Dial for crate::Dial {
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
#[cfg(feature = "hid")]
impl Dial for crate::hid::Panel {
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
