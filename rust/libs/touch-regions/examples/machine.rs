use touch_regions::{Layout, Point, Projection, Region};
fn main() {
    let controls = [Region { id: 7, end: 4 }, Region { id: 99, end: 8 }];
    let corners = [
        Point { x: 0, y: 0 },
        Point { x: 20, y: 0 },
        Point { x: 20, y: 20 },
        Point { x: 0, y: 20 },
        Point { x: 25, y: 0 },
        Point { x: 45, y: 0 },
        Point { x: 45, y: 20 },
        Point { x: 25, y: 20 },
    ];
    let layout = Layout::new(45, 20, &controls, &corners).unwrap();
    let display = Projection::new(Point { x: 5, y: -2 }, 45, 90).unwrap();
    let (x, y) = display.original(Point { x: 65, y: 18 });
    assert_eq!(layout.hit(x, y), Some(99));
    assert_eq!(layout.bounds().smallest_span, 20);
}
