//! A stateful face with an optional local input handler.
use super::{Metrics, Shared, Widget};
use crate::{Area, Edge, Motion, Point, TouchSurface};
use puck_policy::{
    gestures::UNITS,
    model::{Face, Key},
};

pub trait Dial {
    fn face(&self) -> &Face;
    fn press(&mut self, key: Key, now: u64);
    fn turn(&mut self, steps: i32, now: u64) -> bool;
    fn scroll(&mut self, _pixels: i32, _now: u64) {}
}
pub struct Display {
    pub widget: Widget,
    pub presenter: Shared,
    pub surface: TouchSurface,
}
impl Display {
    /// # Safety
    /// Requires an active LVGL display. Hold its lock while using this
    /// view and until the widget is dropped.
    pub unsafe fn new(area: Area, notify: Option<Box<dyn Fn(Edge)>>) -> Self {
        let presenter = Shared::default();
        let widget =
            unsafe { Widget::create(super::lv_screen_active(), area, presenter.clone(), notify) };
        Self {
            widget,
            presenter,
            surface: TouchSurface::default(),
        }
    }
    pub fn show(&mut self, face: &Face) {
        let mut view = self.presenter.borrow_mut();
        if view
            .record(face, Some(&mut self.surface), &Metrics)
            .expect("demo draw plan")
        {
            for area in view.damage() {
                self.widget.invalidate(*area);
            }
        }
    }
    pub fn contact(&mut self, d: &mut dyn Dial, edge: Edge, p: Point, now: u64) -> bool {
        let m = self.surface.pointer(edge, p);
        Self::apply(d, m, now)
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
