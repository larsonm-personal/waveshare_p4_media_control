//! A stateful face with an optional local input handler.
use super::{Metrics, Widget};
use crate::{Edge, Motion, Point, Presenter, TouchSurface};
use puck_dial::{
    Dial,
    gestures::UNITS,
    model::{Face, Key},
};

pub struct Display {
    pub widget: Widget,
    pub presenter: Box<Presenter>,
    pub surface: TouchSurface,
}
impl Display {
    /// The caller chooses the parent screen before creating a dial.
    pub fn new(widget: Widget) -> Self {
        Self {
            widget,
            presenter: Box::default(),
            surface: TouchSurface::default(),
        }
    }
    pub fn show(&mut self, face: &Face) {
        let view = &mut self.presenter;
        if view
            .record(face, Some(&mut self.surface), &Metrics)
            .expect("demo draw plan")
        {
            self.widget.set_frame(view);
            for area in view.damage() {
                self.widget.invalidate(*area);
            }
        }
    }
    pub fn contact(&mut self, d: &mut dyn Dial, edge: Edge, p: Point, now: u64) -> bool {
        let m = self.surface.pointer(edge, p);
        Self::apply(d, m, now)
    }
    /// A browser gesture can be accepted without producing any action.
    /// It must not replace the physical pointer's active contact.
    pub fn browser(&self, d: &mut dyn Dial, start: Point, end: Point, now: u64) -> bool {
        let motion = self.surface.browser(start, end);
        if motion.accepted {
            Self::apply(d, motion, now);
        }
        motion.accepted
    }
    /// Demo dials own scrolling and volume. The touch surface still needs
    /// to know about a detent when scrolling leaves the visible rows intact.
    pub fn turn(&mut self, dial: &mut dyn Dial, steps: i32, now: u64) -> bool {
        if steps != 0 {
            self.surface.list_turned();
        }
        dial.turn(steps, now)
    }
    pub fn collect(&mut self, d: &mut dyn Dial, now: u64) -> bool {
        let mut dirty = false;
        while let Some((edge, p)) = self.widget.take() {
            if self.contact(d, edge, p, now) {
                self.show(d.face());
                dirty = true;
            }
        }
        dirty
    }
    fn apply(d: &mut dyn Dial, m: Motion, now: u64) -> bool {
        if m.key != Key::None {
            d.press(m.key, now);
        }
        if m.pixels != 0 || m.rows != 0 {
            d.scroll(m.pixels - m.rows * UNITS, now);
        }
        m.key != Key::None || m.pixels != 0 || m.rows != 0
    }
}
