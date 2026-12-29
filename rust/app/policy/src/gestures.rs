//! One physical contact. A browser gesture is always complete and cannot
//! replace a finger. Wake fires on down. Other actions need a matching up.
use crate::regions::{Point, controls::Zone};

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

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Button {
    pub key: u32,
    pub local: bool,
    pub immediate: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    pub page: u64,
    pub bindings: u64,
    pub height: i32,
    pub list: bool,
    pub smooth: bool,
    pub inert: bool,
}
#[derive(Clone, Copy, Debug)]
pub enum Edge {
    Probe,
    Down,
    Move,
    Up,
    Lost,
    Browser,
    Turn,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motion {
    pub accepted: bool,
    pub key: u32,
    pub pixels: i32,
    pub rows: i32,
    pub steps: i32,
    pub pressed: u32,
}
#[derive(Clone, Copy, Debug)]
struct Hold {
    page: u64,
    bindings: u64,
    key: u32,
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
    pub fn handle(
        &mut self,
        surface: Surface,
        edge: Edge,
        p: Point,
        end: Point,
        steps: i32,
        pick: impl Fn(Point) -> Button,
    ) -> Motion {
        let mut result = Motion::default();
        let button = |p| {
            if inside(p) {
                pick(p)
            } else {
                Button::default()
            }
        };
        match edge {
            Edge::Probe => {
                result.key = button(p).key;
                return result;
            }
            Edge::Lost => {
                self.0 = None;
                return result;
            }
            Edge::Turn => {
                if surface.inert {
                    return result;
                }
                result.accepted = true;
                if surface.list {
                    result.pixels = steps.saturating_mul(-UNITS / 3);
                    if steps != 0
                        && let Some(h) = self.0.as_mut()
                    {
                        h.key = 0;
                    }
                } else {
                    result.steps = steps;
                }
                return result;
            }
            Edge::Down => {
                self.0 = None;
                if !inside(p) {
                    return result;
                }
                let b = button(p);
                result.accepted = true;
                result.pressed = b.key;
                if b.immediate {
                    result.key = b.key;
                    return result;
                }
                self.0 = Some(Hold {
                    page: surface.page,
                    bindings: surface.bindings,
                    key: b.key,
                    start: p,
                    anchor: p.y,
                    remainder: 0,
                    dragging: false,
                });
                return result;
            }
            Edge::Browser => {
                if self.0.is_some() || !inside(p) {
                    return result;
                }
                if !moved(p, end) {
                    let b = button(p);
                    if b.key == 0 || b.local || button(end) != b {
                        return result;
                    }
                    result.key = b.key;
                } else if surface.list {
                    let mut drag = Hold {
                        page: surface.page,
                        bindings: surface.bindings,
                        key: 0,
                        start: p,
                        anchor: p.y,
                        remainder: 0,
                        dragging: false,
                    };
                    drag.scroll(surface, end, &mut result);
                } else {
                    return result;
                }
                result.accepted = true;
                return result;
            }
            Edge::Move | Edge::Up => (),
        }
        let Some(mut h) = self.0.take() else {
            return result;
        };
        if h.page != surface.page {
            return result;
        }
        if h.bindings != surface.bindings || moved(p, h.start) {
            h.key = 0;
        }
        result.accepted = true;
        if matches!(edge, Edge::Up) && h.key != 0 && button(p).key == h.key {
            result.key = h.key;
            return result;
        }
        if surface.list {
            h.scroll(surface, p, &mut result);
        }
        if matches!(edge, Edge::Move) {
            result.pressed = h.key;
            self.0 = Some(h);
        }
        result
    }
}

impl Hold {
    fn scroll(&mut self, s: Surface, p: Point, r: &mut Motion) {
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
