//! One physical contact. A browser gesture is always complete and cannot
//! replace a finger. Wake fires on down. Other actions need a matching up.
use crate::model::Key;
use crate::regions::{Point, controls::Zone};

mod queue;
pub use queue::{ContactQueue, ContactSample, MAX_CONTACTS, bounded};

pub const RADIUS: i32 = 233;
pub const UNITS: i32 = 60;
pub const THRESHOLD: u32 = 10;

pub fn inside(p: Point) -> bool {
    Zone::Disc(
        Point {
            x: RADIUS,
            y: RADIUS,
        },
        RADIUS,
    )
    .contains(p)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activation {
    #[default]
    Release,
    LocalOnly,
    Immediate,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Button {
    pub key: Key,
    pub activation: Activation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scroll {
    pub height: i32,
    pub smooth: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    pub page: u64,
    pub bindings: u64,
    pub scroll: Option<Scroll>,
    pub inert: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Down,
    Move,
    Up,
    Lost,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motion {
    pub accepted: bool,
    pub key: Key,
    pub pixels: i32,
    pub rows: i32,
    pub steps: i32,
    pub pressed: Key,
}
#[derive(Clone, Copy, Debug)]
struct Hold {
    page: u64,
    bindings: u64,
    key: Key,
    start: Point,
    anchor: i32,
    remainder: i32,
    dragging: bool,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Contact(Option<Hold>);

pub fn moved(a: Point, b: Point) -> bool {
    a.x.abs_diff(b.x) > THRESHOLD || a.y.abs_diff(b.y) > THRESHOLD
}

impl Contact {
    /// A detent during a list drag changes the selection and cancels the tap.
    pub fn turn(&mut self, surface: Surface, steps: i32) -> Motion {
        if surface.inert {
            return Motion::default();
        }
        let mut result = Motion::accepted();
        if surface.scroll.is_some() {
            result.pixels = steps.saturating_mul(-UNITS / 3);
            if steps != 0
                && let Some(hold) = &mut self.0
            {
                hold.key = Key::None;
            }
        } else {
            result.steps = steps;
        }
        result
    }

    /// A complete browser gesture can never start, end or steal a local hold.
    pub fn browser(
        &self,
        surface: Surface,
        start: Point,
        end: Point,
        pick: impl Fn(Point) -> Button,
    ) -> Motion {
        if self.0.is_some() || !inside(start) {
            return Motion::default();
        }
        let mut result = Motion::accepted();
        if moved(start, end) {
            let Some(scroll) = surface.scroll else {
                return Motion::default();
            };
            Hold::new(surface, start, Key::None).scroll(scroll, end, &mut result);
        } else {
            let button = pick(start);
            if button.key == Key::None
                || button.activation == Activation::LocalOnly
                || !inside(end)
                || pick(end) != button
            {
                return Motion::default();
            }
            result.key = button.key;
        }
        result
    }

    pub fn pointer(
        &mut self,
        surface: Surface,
        edge: Edge,
        point: Point,
        pick: impl Fn(Point) -> Button,
    ) -> Motion {
        let mut result = Motion::default();
        match edge {
            Edge::Lost => {
                self.0 = None;
                return result;
            }
            Edge::Down => {
                self.0 = None;
                if !inside(point) {
                    return result;
                }
                let button = pick(point);
                result.accepted = true;
                result.pressed = button.key;
                if button.activation == Activation::Immediate {
                    result.key = button.key;
                } else {
                    self.0 = Some(Hold::new(surface, point, button.key));
                }
                return result;
            }
            Edge::Move | Edge::Up => {}
        }

        let Some(mut hold) = self.0.take() else {
            return result;
        };
        if hold.page != surface.page {
            return result;
        }
        if hold.bindings != surface.bindings || moved(point, hold.start) {
            hold.key = Key::None;
        }
        result.accepted = true;
        if matches!(edge, Edge::Up)
            && hold.key != Key::None
            && inside(point)
            && pick(point).key == hold.key
        {
            result.key = hold.key;
            return result;
        }
        if let Some(scroll) = surface.scroll {
            hold.scroll(scroll, point, &mut result);
        }
        if matches!(edge, Edge::Move) {
            result.pressed = hold.key;
            self.0 = Some(hold);
        }
        result
    }
}

impl Motion {
    fn accepted() -> Self {
        Self {
            accepted: true,
            ..Self::default()
        }
    }
}

impl Hold {
    fn new(surface: Surface, start: Point, key: Key) -> Self {
        Self {
            page: surface.page,
            bindings: surface.bindings,
            key,
            start,
            anchor: start.y,
            remainder: 0,
            dragging: false,
        }
    }

    fn scroll(&mut self, s: Scroll, p: Point, r: &mut Motion) {
        // Preserve signed fractional travel even on reversal or a partial row.
        let dy = p.y.saturating_sub(self.anchor);
        if s.smooth {
            self.dragging |= dy.unsigned_abs() > THRESHOLD;
            if self.dragging {
                self.anchor = p.y;
                let delta = self.remainder.saturating_sub(dy.saturating_mul(UNITS));
                let h = s.height.max(1);
                self.remainder = delta % h;
                r.pixels = delta / h;
            }
        } else {
            let step = (s.height.saturating_mul(2) / 3).max(1);
            let rows = dy / step;
            self.anchor = self.anchor.saturating_add(rows * step);
            r.rows = rows;
        }
    }
}

#[cfg(test)]
mod tests;
