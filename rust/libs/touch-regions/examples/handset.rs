use touch_regions::{Layout, Point, Region};
fn main() {
    let points = [
        Point { x: 0, y: 4 },
        Point { x: 8, y: 0 },
        Point { x: 8, y: 8 },
    ];
    let regions = [Region { id: 41, end: 3 }];
    let layout = Layout::new(8, 8, &regions, &points).unwrap();
    assert_eq!(layout.hit(6., 4.), Some(41));
    assert_eq!(layout.hit(4., 2.), None);
}
