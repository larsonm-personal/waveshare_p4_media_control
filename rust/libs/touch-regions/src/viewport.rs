//! Fit and pan a rectangular drawing within a round viewport. Reachability
//! depends on the bounds of selectable regions, not the SVG margins.
use super::{Bounds, Error, MAX_EXTENT, Point, Projection};

#[derive(Clone, Copy, Debug)]
pub struct Aperture {
    pub radius: i32,
    pub header: i32,
    /// Clear horizontal distance to the nearer obstruction, from the center.
    pub side: i32,
    pub margin: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Lens {
    area: Bounds,
    size: Point,
    display: Aperture,
    base: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub origin: Point,
    pub size: Point,
    pub min: Point,
    pub max: Point,
    pub zoom: f64,
}

fn round(n: f64) -> i32 {
    let i = n as i32;
    let fraction = n - f64::from(i);
    i.saturating_add(i32::from(fraction >= 0.5))
        .saturating_sub(i32::from(fraction <= -0.5))
}

impl Lens {
    /// Size is the intrinsic drawing size. Target is the desired minimum
    /// button span at 1x, capped to a full-diameter drawing.
    pub fn new(area: Bounds, size: Point, display: Aperture, target: i32) -> Result<Self, Error> {
        let Aperture {
            radius,
            header,
            side,
            margin,
        } = display;
        if !(1..=MAX_EXTENT).contains(&size.x)
            || !(1..=MAX_EXTENT).contains(&size.y)
            || !(1..=MAX_EXTENT / 2).contains(&radius)
            || !(1..=radius * 2).contains(&target)
            || !(0..radius * 2).contains(&header)
            || !(1..=radius).contains(&side)
            || !(0..side).contains(&margin)
            || area.left < 0
            || area.top < 0
            || area.right > size.x
            || area.bottom > size.y
            || area.left >= area.right
            || area.top >= area.bottom
            || !(1..=MAX_EXTENT).contains(&area.smallest_span)
        {
            return Err(Error::Extent);
        }
        let base =
            (radius * 2).min((target * size.x + area.smallest_span - 1) / area.smallest_span);
        Ok(Self {
            area,
            size,
            display,
            base,
        })
    }

    pub fn fit(&self, zoom: f64) -> Result<View, Error> {
        // Bounded also for extremely tall, narrow sources. Stay within
        // signed 32-bit coordinates even at the maximum zoom.
        if !(1.0..=2.0).contains(&zoom) {
            return Err(Error::Projection);
        }
        let width = round(f64::from(self.base) * zoom);
        let scale = f64::from(width) / f64::from(self.size.x);
        let px = |v| round(f64::from(v) * scale);
        let a = self.area;
        let l = px(a.left);
        let r = px(a.right);
        let t = px(a.top);
        let b = px(a.bottom);
        let Aperture {
            radius,
            header,
            side,
            margin,
        } = self.display;
        let border = radius - side + margin;
        let center = (radius * 2 - width) / 2;
        let mut min_x = radius * 2 - border - r;
        let mut max_x = border - l;
        if min_x > max_x {
            min_x = center.clamp(max_x, min_x);
            max_x = min_x;
        }
        // The two ends of the chord round independently. Integer square root
        // avoids an FP library dependency, including at perfect squares.
        let reach = (radius - max_x - l).max(min_x + r - radius);
        if reach.abs() > radius {
            return Err(Error::Projection);
        }
        let square = (radius * radius - reach * reach) as u32;
        let half = square.isqrt();
        let top = header.max(radius - half as i32 - i32::from(half * half != square));
        let bottom = radius + half as i32;
        let mut min_y = bottom - margin - b;
        let mut max_y = top + margin - t;
        if min_y > max_y {
            min_y = (radius - (t + b) / 2).clamp(max_y, min_y);
            max_y = min_y;
        }
        Ok(View {
            origin: Point {
                x: center.clamp(min_x, max_x),
                y: max_y,
            },
            size: Point {
                x: width,
                y: px(self.size.y).max(1),
            },
            min: Point { x: min_x, y: min_y },
            max: Point { x: max_x, y: max_y },
            zoom,
        })
    }

    pub fn projection(&self, view: &View) -> Result<Projection, Error> {
        Projection::new(view.origin, self.size.x, view.size.x)
    }

    /// Keep the point under the display center on zoom. Optionally
    /// recenter horizontally (e.g. on returning to the default zoom).
    pub fn zoom(&self, old: &View, zoom: f64, center_x: bool) -> Result<View, Error> {
        let mut view = self.fit(zoom)?;
        if old.size.x < 1 {
            return Err(Error::Projection);
        }
        let ratio = f64::from(view.size.x) / f64::from(old.size.x);
        let radius = self.display.radius;
        let keep = |v| radius.saturating_sub(round((f64::from(radius) - f64::from(v)) * ratio));
        view.place(Point {
            x: if center_x {
                view.origin.x
            } else {
                keep(old.origin.x)
            },
            y: keep(old.origin.y),
        });
        Ok(view)
    }

    pub fn restore(&self, x: f64, y: f64, zoom: f64) -> Result<View, Error> {
        if !x.is_finite() || !y.is_finite() {
            return Err(Error::Projection);
        }
        let mut view = self.fit(zoom)?;
        let at = |fraction: f64, pixels: i32| {
            self.display
                .radius
                .saturating_sub(round(fraction * f64::from(pixels)))
        };
        view.place(Point {
            x: at(x, view.size.x),
            y: at(y, view.size.y),
        });
        Ok(view)
    }

    pub fn center(&self, view: &View) -> (f64, f64) {
        let at = |origin: i32, pixels: i32| {
            (f64::from(self.display.radius) - f64::from(origin)) / f64::from(pixels)
        };
        (
            at(view.origin.x, view.size.x),
            at(view.origin.y, view.size.y),
        )
    }
}

impl View {
    pub fn place(&mut self, p: Point) {
        self.origin = Point {
            x: p.x.clamp(self.min.x, self.max.x),
            y: p.y.clamp(self.min.y, self.max.y),
        };
    }
}
