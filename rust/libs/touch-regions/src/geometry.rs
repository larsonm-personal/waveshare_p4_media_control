use super::{MAX_VERTICES, Point};

#[derive(Copy, Clone)]
struct Edge(Point, Point);

fn edges(poly: &[Point]) -> impl Iterator<Item = Edge> + '_ {
    poly.iter()
        .copied()
        .zip(poly.iter().copied().cycle().skip(1))
        .map(|(a, b)| Edge(a, b))
}

impl Edge {
    // For validation all input coordinates are within 0..=8192.
    fn side(self, p: Point) -> i32 {
        let Self(a, b) = self;
        (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
    }
    fn spans(self, other: Self) -> bool {
        let x = self.side(other.0);
        let y = self.side(other.1);
        (x > 0 && y < 0) || (x < 0 && y > 0)
    }
    fn crosses(self, other: Self) -> bool {
        self.spans(other) && other.spans(self)
    }
    fn contains(self, p: Point) -> bool {
        let Self(a, b) = self;
        (a.x.min(b.x)..=a.x.max(b.x)).contains(&p.x)
            && (a.y.min(b.y)..=a.y.max(b.y)).contains(&p.y)
            && self.side(p) == 0
    }
}

pub(super) fn simple(poly: &[Point]) -> bool {
    let mut area = 0i64;
    for (i, a) in edges(poly).enumerate() {
        if a.0 == a.1 {
            return false;
        }
        area += i64::from(a.0.x * a.1.y - a.0.y * a.1.x);
        for (j, b) in edges(poly).enumerate() {
            if i == j || (i + 1) % poly.len() == j {
                continue;
            }
            if a.contains(b.0) || a.crosses(b) {
                return false;
            }
        }
    }
    area != 0
}

// At y + 1/2 the intersections can be ordered exactly. A denominator
// is at most 16384 and all numerators fit i32, including intermediates.
#[derive(Copy, Clone)]
struct Fraction(i32, i32);

impl Fraction {
    fn less(self, other: Self) -> bool {
        i64::from(self.0) * i64::from(other.1) < i64::from(other.0) * i64::from(self.1)
    }
}

fn cuts<'a>(poly: &[Point], y: i32, out: &'a mut [Fraction; MAX_VERTICES]) -> &'a [Fraction] {
    let level = 2 * y + 1;
    let mut used = 0;
    for Edge(mut a, mut b) in edges(poly) {
        if (a.y > y) == (b.y > y) {
            continue;
        }
        if a.y > b.y {
            core::mem::swap(&mut a, &mut b)
        }
        let cut = Fraction(
            a.x * (2 * b.y - level) + b.x * (level - 2 * a.y),
            2 * (b.y - a.y),
        );
        let mut pos = used;
        while pos > 0 && cut.less(out[pos - 1]) {
            out[pos] = out[pos - 1];
            pos -= 1;
        }
        out[pos] = cut;
        used += 1;
    }
    &out[..used]
}

pub(super) fn overlaps(a: &[Point], b: &[Point]) -> bool {
    if edges(a).any(|first| edges(b).any(|second| first.crosses(second))) {
        return true;
    }
    // Without a proper crossing, edge order can change only at a vertex.
    // Open intervals distinguish coincidence and containment from touching.
    let mut left = [Fraction(0, 1); MAX_VERTICES];
    let mut right = left;
    for p in a.iter().chain(b) {
        let first = cuts(a, p.y, &mut left);
        let second = cuts(b, p.y, &mut right);
        for x in first.chunks_exact(2) {
            for z in second.chunks_exact(2) {
                if x[0].less(z[1]) && z[0].less(x[1]) {
                    return true;
                }
            }
        }
    }
    false
}

pub(super) fn inside(poly: &[Point], x: f64, y: f64) -> bool {
    if !x.is_finite() || !y.is_finite() {
        return false;
    }
    let mut odd = false;
    for Edge(a, b) in edges(poly) {
        // Convert before subtracting. The prepared entry point is also safe
        // if someone passes full-range coordinates from a corrupted profile.
        let (ax, ay) = (f64::from(a.x), f64::from(a.y));
        let (bx, by) = (f64::from(b.x), f64::from(b.y));
        if y < ay.min(by) || y > ay.max(by) {
            continue;
        }
        if x >= ax.min(bx) && x <= ax.max(bx) && (bx - ax) * (y - ay) == (by - ay) * (x - ax) {
            return false;
        }
        if (ay > y) != (by > y) && x < (ax * (by - y) + bx * (y - ay)) / (by - ay) {
            odd = !odd
        }
    }
    odd
}
