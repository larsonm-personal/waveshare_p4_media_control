//! Layout authoring and touch use the same centered coordinates.
//! Inputs are in dial pixels. Tangent circles touch a rectangle but two
//! neighboring rectangular targets can share an edge.
use super::BOTTOM_BAR;
use crate::gestures::RADIUS;
use crate::regions::{
    Point,
    controls::{Zone, midpoint},
};

fn square(n: i32) -> i32 {
    n * n
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
/// Center x, center y, width and height. Drawing bounds use the top-left corner.
pub struct Rect(pub i32, pub i32, pub i32, pub i32);
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
/// Text anchor x, y and available width.
pub struct At(pub i32, pub i32, pub i32);
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
/// Inner and outer radii, then clockwise start and end in degrees from the top.
pub struct Sector(pub i32, pub i32, pub i32, pub i32);
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
/// Center x, center y and radius.
pub struct Circle(pub i32, pub i32, pub i32);

impl Circle {
    pub fn on_dial(self) -> bool {
        let Self(x, y, radius) = self;
        (0..=RADIUS).contains(&radius) && square(x) + square(y) <= square(RADIUS - radius)
    }

    /// The dial treats a shared boundary point as a hit on either circle.
    pub fn touches(self, other: Self) -> bool {
        square(self.0 - other.0) + square(self.1 - other.1) <= square(self.2 + other.2)
    }
}

impl Rect {
    pub fn zone(self) -> Zone {
        Zone::Rectangle(
            Point {
                x: self.0,
                y: self.1,
            },
            self.2,
            self.3,
        )
    }
    /// Translate a centered hit rectangle into its upper-left drawing bounds.
    pub fn bounds(self) -> Rect {
        Rect(self.0 - self.2 / 2, self.1 - self.3 / 2, self.2, self.3)
    }

    pub fn overlaps(self, other: Self) -> bool {
        2 * (self.0 - other.0).abs() < self.2 + other.2
            && 2 * (self.1 - other.1).abs() < self.3 + other.3
    }
    pub fn touches(self, c: &Circle) -> bool {
        let dx = ((self.0 - c.0).abs() - self.2 / 2).max(0);
        let dy = ((self.1 - c.1).abs() - self.3 / 2).max(0);
        square(dx) + square(dy) <= square(c.2)
    }
    pub fn on_dial(self) -> bool {
        square(self.0.abs() + (self.2 + 1) / 2) + square(self.1.abs() + self.3 / 2)
            <= square(RADIUS)
    }
    pub fn top(self) -> i32 {
        self.1 - self.3 / 2
    }
    pub fn bottom(self) -> i32 {
        self.1 + self.3 / 2
    }
}

impl At {
    pub fn shift(self, y: i32) -> At {
        At(self.0, self.1 + y, self.2)
    }
}

/// Document validation and the panel must agree on the space available
/// after the outer rim, including the label position on a scene tile.
impl Sector {
    pub fn ring_edge(self) -> i32 {
        self.1.min(212)
    }
    pub fn thickness(self) -> i32 {
        self.ring_edge() - self.0 - 3
    }
    pub fn ring_label(self) -> Point {
        midpoint(self.2, self.3, self.ring_edge() - self.thickness() / 2 + 2)
    }
    pub fn tile_edge(self) -> i32 {
        self.1.min(RADIUS - 6)
    }
    pub fn tile_label(self) -> Point {
        midpoint(self.2, self.3, (self.0 + self.tile_edge()) / 2 - 5)
    }
    pub fn zone(self) -> Zone {
        Zone::Sector(self.0, self.1, self.2, self.3)
    }

    fn covers(self, a: i32) -> bool {
        if self.2 <= self.3 {
            (self.2..self.3).contains(&a)
        } else {
            a >= self.2 || a < self.3
        }
    }
    pub fn crosses(self, other: Self) -> bool {
        self.0 < other.1 && self.1 > other.0 && (self.covers(other.2) || other.covers(self.2))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListGeometry {
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub exit: Rect,
}
impl Default for ListGeometry {
    fn default() -> Self {
        Self {
            y: 0,
            width: 332,
            height: 60,
            exit: BOTTOM_BAR,
        }
    }
}
impl ListGeometry {
    pub fn row_zone(self, slot: i32, offset: i32) -> Option<Zone> {
        let half = self.width / 2;
        let y = self.top() + slot * self.height - offset;
        let top = y.max(self.top());
        let bottom = (y + self.height).min(self.bottom());
        (top < bottom).then_some(Zone::Row(
            Point { x: -half, y: top },
            Point { x: half, y: bottom },
        ))
    }
    pub fn top(self) -> i32 {
        self.y - 2 * self.height
    }
    pub fn bottom(self) -> i32 {
        self.y + 2 * self.height
    }
    pub fn center(self, row: i32) -> i32 {
        self.top() + row * self.height + self.height / 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn circles_include_their_rim() {
        let target = Circle(0, RADIUS - 30, 30);
        assert!(target.on_dial());
        assert!(!Circle(1, RADIUS - 30, 30).on_dial());
        assert!(!Circle(0, 0, RADIUS + 1).on_dial());
        assert!(!Circle(0, 0, -1).on_dial());
        assert!(target.touches(Circle(0, RADIUS - 100, 40)));
        assert!(!target.touches(Circle(0, RADIUS - 101, 40)));
    }

    #[test]
    fn adjacent_edges_and_wrap() {
        let top = Sector(137, 233, 315, 45);
        assert!(!top.crosses(Sector(137, 233, 45, 135)));
        assert!(!top.crosses(Sector(137, 233, 225, 315)));
        assert!(top.crosses(Sector(137, 233, 44, 135)));
        assert!(top.crosses(Sector(137, 233, 225, 316)));
        assert!(!top.crosses(Sector(0, 137, 5, 35)));
        assert!(top.crosses(Sector(0, 138, 5, 35)));
        let center = Rect(0, 0, 50, 50);
        assert!(!center.overlaps(Rect(0, 50, 50, 50)));
        assert!(center.touches(&Circle(0, 55, 30)));
        assert!(!center.touches(&Circle(0, 56, 30)));
    }
}
