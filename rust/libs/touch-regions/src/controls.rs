//! Integer hit tests for a radial control surface. Origin at its center,
//! positive Y down. The caller orders targets and chooses edge conventions.
use super::{MAX_EXTENT, Point};

// Quarter wave. round(1e9 * sin(angle)), sampled at half-degrees to
// cover the midpoint of an odd sweep. Axes and diagonals are exact.
const SINE: [i32; 181] = [
    0, 8726535, 17452406, 26176948, 34899497, 43619387, 52335956, 61048540, 69756474, 78459096,
    87155743, 95845753, 104528463, 113203214, 121869343, 130526192, 139173101, 147809411,
    156434465, 165047606, 173648178, 182235525, 190808995, 199367934, 207911691, 216439614,
    224951054, 233445364, 241921896, 250380004, 258819045, 267238376, 275637356, 284015345,
    292371705, 300705800, 309016994, 317304656, 325568154, 333806859, 342020143, 350207381,
    358367950, 366501227, 374606593, 382683432, 390731128, 398749069, 406736643, 414693243,
    422618262, 430511097, 438371147, 446197813, 453990500, 461748613, 469471563, 477158760,
    484809620, 492423560, 500000000, 507538363, 515038075, 522498565, 529919264, 537299608,
    544639035, 551936985, 559192903, 566406237, 573576436, 580702956, 587785252, 594822787,
    601815023, 608761429, 615661475, 622514637, 629320391, 636078220, 642787610, 649448048,
    656059029, 662620048, 669130606, 675590208, 681998360, 688354576, 694658370, 700909264,
    707106781, 713250449, 719339800, 725374371, 731353702, 737277337, 743144825, 748955721,
    754709580, 760405966, 766044443, 771624583, 777145961, 782608157, 788010754, 793353340,
    798635510, 803856861, 809016994, 814115518, 819152044, 824126189, 829037573, 833885822,
    838670568, 843391446, 848048096, 852640164, 857167301, 861629160, 866025404, 870355696,
    874619707, 878817113, 882947593, 887010833, 891006524, 894934362, 898794046, 902585284,
    906307787, 909961271, 913545458, 917060074, 920504853, 923879533, 927183855, 930417568,
    933580426, 936672189, 939692621, 942641491, 945518576, 948323655, 951056516, 953716951,
    956304756, 958819735, 961261696, 963630453, 965925826, 968147640, 970295726, 972369920,
    974370065, 976296007, 978147601, 979924705, 981627183, 983254908, 984807753, 986285602,
    987688341, 989015863, 990268069, 991444861, 992546152, 993571856, 994521895, 995396198,
    996194698, 996917334, 997564050, 998134798, 998629535, 999048222, 999390827, 999657325,
    999847695, 999961923, 1000000000,
];

fn half_sine(units: i32) -> i64 {
    let a = units.rem_euclid(720);
    let n = (a % 360).min(360 - a % 360);
    i64::from(SINE[n as usize]) * if a >= 360 { -1 } else { 1 }
}

fn sine(degrees: i32) -> i64 {
    half_sine(degrees * 2)
}

/// Place a label on the midline of a clockwise arc, rounded to a pixel.
pub fn midpoint(start: i32, end: i32, distance: i32) -> Point {
    let start = start.rem_euclid(360);
    let angle = 2 * start + (end.rem_euclid(360) - start).rem_euclid(360);
    let scaled = |n: i64| {
        let d = n * i64::from(distance);
        ((d + d.signum() * 500_000_000) / 1_000_000_000) as i32
    };
    Point {
        x: scaled(half_sine(angle)),
        y: scaled(-half_sine(angle + 180)),
    }
}

// Compare clockwise angles from twelve o'clock. The origin has angle zero.
fn at_least(p: Point, degrees: i32) -> bool {
    if p.x == 0 && p.y == 0 {
        return degrees == 0;
    }
    let second = p.x < 0 || (p.x == 0 && p.y > 0);
    if second != (degrees >= 180) {
        return second;
    }
    sine(degrees) * i64::from(p.y) + sine(degrees + 90) * i64::from(p.x) >= 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// Radius excluded. Also used for a round viewport.
    Disc(Point, i32),
    /// Radius included.
    Button(Point, i32),
    /// Center and dimensions, strict half-width and half-height.
    Rectangle(Point, i32, i32),
    /// Top-left inclusive, bottom-right exclusive.
    Row(Point, Point),
    /// `[inner, outer)` pixels and `[start, end)` degrees clockwise from
    /// twelve o'clock. A start greater than the end crosses zero.
    Sector(i32, i32, i32, i32),
}

fn bounded(p: Point) -> bool {
    p.x.unsigned_abs().max(p.y.unsigned_abs()) <= MAX_EXTENT as u32
}

impl Zone {
    pub fn valid(self) -> bool {
        let span = |v| (0..=MAX_EXTENT).contains(&v);
        match self {
            Self::Disc(c, r) | Self::Button(c, r) => bounded(c) && span(r),
            Self::Rectangle(c, w, h) => bounded(c) && span(w) && span(h),
            Self::Row(a, b) => bounded(a) && bounded(b) && a.x <= b.x && a.y <= b.y,
            Self::Sector(i, o, a, b) => {
                span(i) && span(o) && i <= o && (0..360).contains(&a) && (0..=360).contains(&b)
            }
        }
    }

    /// Use the same origin for the zone and the contact. Invalid zones
    /// or points outside the supported coordinate range always miss.
    pub fn contains(self, p: Point) -> bool {
        if !bounded(p) || !self.valid() {
            return false;
        }
        let square = |n: i32| n * n;
        let distance = |c: Point| square(p.x - c.x) + square(p.y - c.y);
        match self {
            Self::Disc(c, r) => distance(c) < square(r),
            Self::Button(c, r) => distance(c) <= square(r),
            Self::Rectangle(c, w, h) => (p.x - c.x).abs() < w / 2 && (p.y - c.y).abs() < h / 2,
            Self::Row(a, b) => (a.x..b.x).contains(&p.x) && (a.y..b.y).contains(&p.y),
            Self::Sector(i, o, a, b) => {
                let d = distance(Point::default());
                if d < square(i) || d >= square(o) {
                    return false;
                }
                let from = at_least(p, a);
                let before = b == 360 || !at_least(p, b);
                if a <= b {
                    from && before
                } else {
                    from || before
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edge_conventions() {
        let c = Point::default();
        let p = Point { x: 0, y: -10 };
        assert!(Zone::Button(c, 10).contains(p));
        assert!(!Zone::Disc(c, 10).contains(p));
        assert!(!Zone::Rectangle(c, 21, 21).contains(p));
        assert!(Zone::Row(p, Point { x: 1, y: 1 }).contains(p));
        assert!(!Zone::Row(p, Point { x: 0, y: 1 }).contains(p));
        assert!(Zone::Sector(10, 11, 315, 45).contains(p));
        assert!(!Zone::Sector(0, 10, 0, 90).contains(p));
        assert!(!Zone::Disc(c, i32::MAX).contains(p));
        assert!(!Zone::Button(c, 20).contains(Point { x: i32::MIN, y: 0 }));
    }
    #[test]
    fn integer_degree_intervals_agree_with_reference() {
        extern crate std;
        for x in -42..=42 {
            for y in -42..=42 {
                let p = Point { x, y };
                let angle = f64::from(x)
                    .atan2(f64::from(-y))
                    .to_degrees()
                    .rem_euclid(360.);
                for boundary in 0..360 {
                    assert_eq!(
                        at_least(p, boundary),
                        angle >= f64::from(boundary),
                        "{p:?}, {angle} and {boundary}"
                    );
                }
            }
        }
    }
}
