//! Read-only receiver and player display. The caller owns the clock,
//! settings and I/O. Only the optional step trial can propose a write.
#![forbid(unsafe_code)]

use avr_control::{Power, owned::Reading};
use puck_dial::{
    menu::{Request, Session},
    model::{self, Face, Key, Screen, View},
};
mod input;
mod player;
mod poll;
mod screen;
#[cfg(feature = "step")]
pub mod step;

pub use player::{Match, Player};
pub use poll::{Poll, Status};
pub use screen::{describe, idle};

const EXPIRY: u64 = 6000;

#[derive(Default)]
pub struct Monitor {
    pub poll: Poll,
    pub face: Face,
    pub power: model::Power,
    menu: Session,
    shown: Status,
    started: Option<u64>,
    player: Option<(String, Player)>,
}
impl Monitor {
    pub fn new(now: u64, face: Face) -> Self {
        let mut dial = Self {
            face,
            ..Self::default()
        };
        dial.power.accept(now, Key::Wake, false);
        dial.face.sync_settings();
        dial.compose(now);
        dial
    }
    pub fn begin(&mut self, start: u64) {
        self.started = Some(start);
    }
    pub fn pending(&self) -> bool {
        self.started.is_some()
    }
    pub fn attached(&self) -> bool {
        self.player.is_some()
    }
    pub fn finish(&mut self, result: Option<Reading>, now: u64, details: bool) {
        let Some(start) = self.started.take() else {
            return;
        };
        if let Some(result) = result {
            self.poll.record(result, start, now, details);
        } else {
            self.poll.failed("No data", now);
        }
        self.compose(now);
    }
    pub fn observe(&mut self, input: &str, player: Player, now: u64) -> Match {
        let result = player.check(&self.poll, input, now);
        match result {
            Match::Attached => self.player = Some((input.into(), player)),
            Match::Idle | Match::Inactive => self.player = None,
            _ => return result,
        }
        self.compose(now);
        result
    }
    pub fn compose(&mut self, now: u64) {
        self.shown = self.poll.status(now);
        let mut next = match self.poll.reading(now) {
            Some(ref r) => describe(r, self.face.settings),
            None => idle(self.poll.unavailable(now), self.face.settings),
        };
        if let Some((input, p)) = &self.player {
            if p.check(&self.poll, input, now) == Match::Attached {
                next.observer = "ROOM DIRECT".into();
                p.show(&mut next, now);
            } else {
                self.player = None;
            }
        }
        next.observer_settings = true;
        next.pages = self.face.pages.clone();
        next.view = self.face.view;
        next.list = self.face.list;
        next.screen = self.power.screen;
        self.face = next;
    }
    pub fn press(&mut self, k: Key, now: u64) {
        if self.power.accept(now, k, false) {
            self.face.edit(&mut self.menu, Request::Press(k));
        }
        self.compose(now);
    }
    pub fn turn(&mut self, steps: i32, now: u64) -> bool {
        if steps == 0 || !self.power.accept(now, Key::None, true) {
            return false;
        }
        let waking = self.face.screen != self.power.screen;
        self.face.screen = self.power.screen;
        if !self.face.scrolling() {
            return waking;
        }
        self.face.turn_list(&mut self.menu, steps);
        true
    }
    pub fn scroll(&mut self, pixels: i32, now: u64) {
        if self.power.accept(now, Key::None, false) {
            self.face.edit(&mut self.menu, Request::Scroll(pixels));
        }
    }
    pub fn tick(&mut self, now: u64) -> bool {
        let on = self.poll.current(now).is_some_and(|z| z.power == Power::On);
        self.power.update(now, on, &self.face.settings);
        if self.shown != self.poll.status(now)
            || self.face.screen != self.power.screen
            || self.player.as_ref().is_some_and(|(_, p)| !p.fresh(now))
        {
            self.compose(now);
            return true;
        }
        let Some((_, player)) = &self.player else {
            return false;
        };
        let f = &mut self.face;
        if !f.playing
            || f.progress.is_none()
            || player.rate <= 0.
            || f.view != View::Home
            || f.screen != Screen::Awake
        {
            return false;
        }
        let before = f.clock_reading();
        player.show_clock(f, now);
        before != f.clock_reading()
    }
}

#[cfg(test)]
mod tests;
