//! Owned hit testing for controls that stay installed across many frames.
use super::{Bounds, Error, Layout, MAX_EXTENT, Point, Region, inside, parts};
use alloc::{boxed::Box, vec::Vec};

// Layout validation limits coordinates to 0..=8192.
const _: () = assert!(MAX_EXTENT <= u16::MAX as i32);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    region: Region,
    left: u16,
    right: u16,
    top: u16,
    bottom: u16,
}

/// A validated set of immutable polygons. A per-polygon bounding box
/// skips the full edge test for distant points. Queries allocate nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexedLayout {
    points: Box<[Point]>,
    entries: Box<[Entry]>,
    bounds: Bounds,
}

impl IndexedLayout {
    /// Take ownership of the vertices and keep the original region order.
    /// The same rules as [Layout::new] apply, including shared boundaries.
    pub fn new(
        width: i32,
        height: i32,
        regions: &[Region],
        points: Vec<Point>,
    ) -> Result<Self, Error> {
        let bounds = Layout::new(width, height, regions, &points)?.bounds();
        let mut entries = Vec::with_capacity(regions.len());
        for (&region, (_, polygon)) in regions.iter().zip(parts(regions, &points)) {
            let b = Bounds::of(polygon);
            entries.push(Entry {
                region,
                left: b.left as u16,
                right: b.right as u16,
                top: b.top as u16,
                bottom: b.bottom as u16,
            });
        }
        Ok(Self {
            points: points.into_boxed_slice(),
            entries: entries.into_boxed_slice(),
            bounds,
        })
    }

    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    pub fn region_count(&self) -> usize {
        self.entries.len()
    }

    /// Zero-based position in the original region list, independent of IDs.
    pub fn polygon(&self, index: usize) -> Option<&[Point]> {
        let end = self.entries.get(index)?.region.end as usize;
        let start = if index == 0 {
            0
        } else {
            self.entries[index - 1].region.end as usize
        };
        Some(&self.points[start..end])
    }

    /// Pick by position. Use [Self::hit] for the original caller-defined ID.
    pub fn hit_index(&self, x: f64, y: f64) -> Option<usize> {
        let b = self.bounds;
        if !(x > f64::from(b.left)
            && x < f64::from(b.right)
            && y > f64::from(b.top)
            && y < f64::from(b.bottom))
        {
            return None;
        }
        // Converting nonnegative coordinates once keeps the inner loop
        // integer-only. A point exactly on a minimum edge still goes to
        // the strict polygon test with its original subpixel coordinates.
        let (col, row) = (x as u16, y as u16);
        for (i, entry) in self.entries.iter().enumerate() {
            if row < entry.top || row >= entry.bottom || col < entry.left || col >= entry.right {
                continue;
            }
            if inside(self.polygon(i)?, x, y) {
                return Some(i);
            }
        }
        None
    }

    pub fn hit(&self, x: f64, y: f64) -> Option<u32> {
        let i = self.hit_index(x, y)?;
        Some(self.entries[i].region.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_add_eight_bytes_per_polygon() {
        assert_eq!(size_of::<Entry>(), size_of::<Region>() + 8);
    }
}
