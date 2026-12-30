//! Inclusive panel rectangles and bounded invalidation. Each changed
//! command contributes its old and new bounds. Merge overlaps until
//! there are at most twelve disjoint rectangles, or refresh the panel.
use super::frame::Frame;
use puck_dial::model::DIAMETER;

const EDGE: i32 = DIAMETER - 1;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Area {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}
impl Area {
    pub const FULL: Self = Self {
        x1: 0,
        y1: 0,
        x2: EDGE,
        y2: EDGE,
    };
    pub fn rect(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            x1: x,
            y1: y,
            x2: x + w - 1,
            y2: y + h - 1,
        }
    }
    pub fn overlaps(self, b: Self) -> bool {
        !self.intersect(b).is_empty()
    }
    pub fn offset(self, x: i32, y: i32) -> Self {
        Self {
            x1: self.x1 + x,
            x2: self.x2 + x,
            y1: self.y1 + y,
            y2: self.y2 + y,
        }
    }
    pub fn grow(self, n: i32) -> Self {
        Self {
            x1: self.x1 - n,
            x2: self.x2 + n,
            y1: self.y1 - n,
            y2: self.y2 + n,
        }
    }
    pub fn intersect(self, b: Self) -> Self {
        Self {
            x1: self.x1.max(b.x1),
            x2: self.x2.min(b.x2),
            y1: self.y1.max(b.y1),
            y2: self.y2.min(b.y2),
        }
    }
    pub(super) fn is_empty(self) -> bool {
        self.x1 > self.x2 || self.y1 > self.y2
    }
    pub(super) fn union(self, b: Self) -> Self {
        Self {
            x1: self.x1.min(b.x1),
            x2: self.x2.max(b.x2),
            y1: self.y1.min(b.y1),
            y2: self.y2.max(b.y2),
        }
    }
}

#[derive(Default)]
pub(super) struct Damage {
    boxes: [Area; 12],
    count: usize,
}
impl Damage {
    fn full(&mut self) {
        self.count = 1;
        self.boxes[0] = Area::FULL;
    }
    fn add(&mut self, a: Area) {
        if !Area::FULL.overlaps(a) {
            return;
        }
        let mut a = a.intersect(Area::FULL);
        let mut i = 0;
        while i < self.count {
            if !a.overlaps(self.boxes[i]) {
                i += 1;
                continue;
            }
            a = a.union(self.boxes[i]);
            self.count -= 1;
            self.boxes[i] = self.boxes[self.count];
            i = 0;
        }
        if self.count == self.boxes.len() {
            self.full();
        } else {
            self.boxes[self.count] = a;
            self.count += 1;
        }
    }
    pub(super) fn areas(&self) -> &[Area] {
        &self.boxes[..self.count]
    }
    pub(super) fn between(&mut self, before: &Frame, after: &Frame) {
        self.count = 0;
        if before.data.ops.is_empty() {
            return self.full();
        }
        for i in 0..before.data.ops.len().max(after.data.ops.len()) {
            if before.same_at(after, i) {
                continue;
            }
            if let Some(&area) = before.extents.get(i) {
                self.add(area);
            }
            if let Some(&area) = after.extents.get(i) {
                self.add(area);
            }
        }
    }
}
