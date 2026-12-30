#![no_std]
#![forbid(unsafe_code)]
//! Bounded simple polygons. Integer layout checks, strict interior selection
//! and one uniform scale. No drawing, identifiers beyond a number or actions.

#[cfg(feature = "alloc")]
extern crate alloc;
#[cfg(feature = "alloc")]
mod indexed;
#[cfg(feature = "alloc")]
pub use indexed::IndexedLayout;

pub mod controls;
mod geometry;
pub mod viewport;
use geometry::{inside, overlaps, simple};

pub const MAX_REGIONS: usize = 128;
pub const MAX_VERTICES: usize = 64;
pub const MAX_EXTENT: i32 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// An application ID and exclusive end in the shared array of points.
/// The first region begins at zero. Later regions start at the preceding end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub id: u32,
    pub end: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub smallest_span: i32,
}

impl Bounds {
    fn empty() -> Self {
        Self {
            left: MAX_EXTENT,
            top: MAX_EXTENT,
            right: 0,
            bottom: 0,
            smallest_span: MAX_EXTENT,
        }
    }
    fn enclose(&mut self, p: Point) {
        self.left = self.left.min(p.x);
        self.top = self.top.min(p.y);
        self.right = self.right.max(p.x);
        self.bottom = self.bottom.max(p.y);
    }
    fn of(points: &[Point]) -> Self {
        let mut b = Self::empty();
        for &p in points {
            b.enclose(p);
        }
        b.smallest_span = (b.right - b.left).min(b.bottom - b.top);
        b
    }
    fn disjoint(self, other: Self) -> bool {
        self.right <= other.left
            || self.bottom <= other.top
            || other.right <= self.left
            || other.bottom <= self.top
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Count,
    Offsets,
    Extent,
    Identifier(u32),
    Invalid(u32),
    Overlap(u32, u32),
    Projection,
}

#[derive(Clone, Copy, Debug)]
pub struct Layout<'a> {
    points: &'a [Point],
    regions: &'a [Region],
    bounds: Bounds,
}

fn parts<'a>(
    regions: &'a [Region],
    points: &'a [Point],
) -> impl Iterator<Item = (u32, &'a [Point])> {
    let mut start = 0;
    regions.iter().map(move |r| {
        let end = r.end as usize;
        let part = &points[start..end];
        start = end;
        (r.id, part)
    })
}

fn check_offsets(regions: &[Region], points: &[Point]) -> Result<(), Error> {
    if regions.is_empty()
        || regions.len() > MAX_REGIONS
        || points.len() > MAX_REGIONS * MAX_VERTICES
    {
        return Err(Error::Count);
    }
    let mut start = 0;
    for r in regions {
        let end = r.end as usize;
        if !(3..=MAX_VERTICES).contains(&end.saturating_sub(start)) || end > points.len() {
            return Err(Error::Offsets);
        }
        start = end;
    }
    if start != points.len() {
        return Err(Error::Offsets);
    }
    Ok(())
}

impl<'a> Layout<'a> {
    /// Validate once at installation. Coordinates include the outside edges
    /// of the specified image. Adjacent regions may share their boundary.
    pub fn new(
        width: i32,
        height: i32,
        regions: &'a [Region],
        points: &'a [Point],
    ) -> Result<Self, Error> {
        check_offsets(regions, points)?;
        if !(1..=MAX_EXTENT).contains(&width)
            || !(1..=MAX_EXTENT).contains(&height)
            || points
                .iter()
                .any(|p| !(0..=width).contains(&p.x) || !(0..=height).contains(&p.y))
        {
            return Err(Error::Extent);
        }
        let mut bounds = Bounds::empty();
        for (index, (id, poly)) in parts(regions, points).enumerate() {
            if id == 0 || regions[..index].iter().any(|r| r.id == id) {
                return Err(Error::Identifier(id));
            }
            if !simple(poly) {
                return Err(Error::Invalid(id));
            }
            let b = Bounds::of(poly);
            for (other, q) in parts(&regions[..index], points) {
                if !b.disjoint(Bounds::of(q)) && overlaps(poly, q) {
                    return Err(Error::Overlap(other, id));
                }
            }
            bounds.enclose(Point {
                x: b.left,
                y: b.top,
            });
            bounds.enclose(Point {
                x: b.right,
                y: b.bottom,
            });
            bounds.smallest_span = bounds.smallest_span.min(b.smallest_span);
        }
        Ok(Self {
            points,
            regions,
            bounds,
        })
    }

    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    pub fn hit(&self, x: f64, y: f64) -> Option<u32> {
        parts(self.regions, self.points)
            .find(|(_, polygon)| inside(polygon, x, y))
            .map(|(id, _)| id)
    }
}

/// Query an immutable layout already validated by the owner. For clients
/// that cannot retain a Rust borrow between calls. Check all offsets again
/// and return an error if more than one region claims the same coordinate.
pub fn hit_prepared(
    regions: &[Region],
    points: &[Point],
    x: f64,
    y: f64,
) -> Result<Option<u32>, Error> {
    check_offsets(regions, points)?;
    let mut found = None;
    for (id, poly) in parts(regions, points) {
        if id == 0 {
            return Err(Error::Identifier(id));
        }
        if inside(poly, x, y) {
            if let Some(previous) = found {
                return Err(Error::Overlap(previous, id));
            }
            found = Some(id);
        }
    }
    Ok(found)
}

#[derive(Clone, Copy, Debug)]
pub struct Projection {
    origin: Point,
    ratio: f64,
}

impl Projection {
    /// Source width is in layout units. Output width is in pixels.
    pub fn new(origin: Point, width: i32, pixels: i32) -> Result<Self, Error> {
        if !(1..=MAX_EXTENT).contains(&width) || pixels <= 0 {
            return Err(Error::Projection);
        }
        Ok(Self {
            origin,
            ratio: f64::from(pixels) / f64::from(width),
        })
    }

    pub fn project(&self, point: Point) -> Result<Point, Error> {
        let place = |input: i32, base: i32| {
            if !(0..=MAX_EXTENT).contains(&input) {
                return Err(Error::Extent);
            }
            // Match rounding the nonnegative scaled distance before adding
            // the signed origin, even for widths with inexact binary ratios.
            let value = f64::from(input) * self.ratio;
            let whole = value as i64;
            let nearest = whole + i64::from(value - whole as f64 >= 0.5);
            let offset = i32::try_from(nearest).map_err(|_| Error::Projection)?;
            base.checked_add(offset).ok_or(Error::Projection)
        };
        Ok(Point {
            x: place(point.x, self.origin.x)?,
            y: place(point.y, self.origin.y)?,
        })
    }

    /// Lend a complete projected polygon and its bounds to the caller. Validate the last
    /// point before publishing the first. Negative screen positions are
    /// common when a zoomed image extends outside its viewport.
    pub fn outline<T>(
        &self,
        polygon: &[Point],
        consume: impl FnOnce(&[Point], Bounds) -> T,
    ) -> Result<T, Error> {
        if !(3..=MAX_VERTICES).contains(&polygon.len()) {
            return Err(Error::Count);
        }
        let mut scratch = [Point::default(); MAX_VERTICES];
        let first = self.project(polygon[0])?;
        scratch[0] = first;
        let mut b = Bounds {
            left: first.x,
            top: first.y,
            right: first.x,
            bottom: first.y,
            smallest_span: 0,
        };
        for (dst, &point) in scratch[1..].iter_mut().zip(&polygon[1..]) {
            *dst = self.project(point)?;
            b.enclose(*dst);
        }
        // Each offset is nonnegative and fits i32 before the common
        // origin is added, so both spans fit i32 even across zero.
        b.smallest_span = (b.right - b.left).min(b.bottom - b.top);
        Ok(consume(&scratch[..polygon.len()], b))
    }

    pub fn original(&self, screen: Point) -> (f64, f64) {
        (
            (f64::from(screen.x) - f64::from(self.origin.x)) / self.ratio,
            (f64::from(screen.y) - f64::from(self.origin.y)) / self.ratio,
        )
    }
}
