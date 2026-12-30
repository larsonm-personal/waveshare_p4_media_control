use super::*;
use crate::platform::task;
use puck_dial::model::{Face, Key};
use puck_sim::hid::Panel;

pub(super) struct Hid {
    panel: Box<Panel>,
    previous: String,
    minimum: u32,
}
impl Hid {
    pub fn new() -> Self {
        println!("Simulated Bluetooth peers. No radio or live equipment.");
        Self {
            panel: Box::new(Panel::new(now())),
            previous: String::new(),
            minimum: u32::MAX,
        }
    }
}
impl Dial for Hid {
    fn face(&self) -> &Face {
        &self.panel.face
    }
    fn press(&mut self, key: Key, time: u64) {
        self.panel.press(key, time);
    }
    fn turn(&mut self, steps: i32, time: u64) -> bool {
        self.panel.turn(steps, time)
    }
}
impl Exercise for Hid {
    fn poll(&mut self, line: Option<&str>, time: u64) -> bool {
        let input = line.is_some_and(|s| self.panel.event(s, time));
        let changed = self.panel.tick(time);
        if input {
            let left = task::stack_left();
            if left < self.minimum {
                self.minimum = left;
                println!("Keyboard stack {left}");
            }
        }
        input || changed
    }
    fn report(&mut self) {
        report(&mut self.panel.room.run.host.log);
        let status = &mut self.panel.keyboard.status;
        if !status.is_empty() {
            println!("{status}");
            status.clear();
        }
        let message = self.panel.report();
        if message != self.previous {
            println!("{message}");
            self.previous = message;
        }
    }
}
