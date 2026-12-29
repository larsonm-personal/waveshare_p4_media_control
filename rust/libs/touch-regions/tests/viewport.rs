use touch_regions::{
    Bounds, Point,
    viewport::{Aperture, Lens},
};

#[test]
fn chord_and_fit_against_floating_point_reference() {
    let size = Point { x: 500, y: 1300 };
    let display = Aperture {
        radius: 233,
        header: 100,
        side: 206,
        margin: 12,
    };
    let area = Bounds {
        left: 36,
        right: 458,
        top: 14,
        bottom: 1149,
        smallest_span: 72,
    };
    for target in 1..=466 {
        let lens = Lens::new(area, size, display, target).unwrap();
        let base = (target * 500 + 71) / 72;
        for zoom in [1., 1.12, 1.5, 2.] {
            let v = lens.fit(zoom).unwrap();
            let width = (f64::from(base.min(466)) * zoom).round() as i32;
            assert_eq!(width, v.size.x);
            let px = |n| (f64::from(n) * (f64::from(width) / 500.)).round() as i32;
            let reach = (233 - v.max.x - px(36)).max(v.min.x + px(458) - 233);
            let half = f64::from(233 * 233 - reach * reach).sqrt();
            let top = ((233. - half) as i32).max(100) + 12 - px(14);
            let bottom = (233. + half) as i32 - 12 - px(1149);
            if bottom <= top {
                assert_eq!((v.min.y, v.max.y), (bottom, top));
            } else {
                assert_eq!(v.min.y, v.max.y);
            }
            let (x, y) = lens.center(&v);
            assert_eq!(v, lens.restore(x, y, zoom).unwrap());
        }
    }
}
#[test]
fn pan_and_zoom_keep_coordinates_visible_and_bounded() {
    let area = Bounds {
        left: 0,
        right: 500,
        top: 50,
        bottom: 1750,
        smallest_span: 31,
    };
    let lens = Lens::new(
        area,
        Point { x: 500, y: 1800 },
        Aperture {
            radius: 233,
            header: 108,
            side: 209,
            margin: 12,
        },
        60,
    )
    .unwrap();
    let mut v = lens.fit(1.).unwrap();
    v.place(Point { x: 0, y: -700 });
    let loc = lens.center(&v);
    let bigger = lens.zoom(&v, 1.5, false).unwrap();
    let next = lens.center(&bigger);
    assert!((loc.0 - next.0).abs() < 0.001 && (loc.1 - next.1).abs() < 0.001);
    v.place(Point {
        x: i32::MAX,
        y: i32::MIN,
    });
    assert_eq!(
        v.origin,
        Point {
            x: v.max.x,
            y: v.min.y
        }
    );
    assert!(lens.fit(f64::INFINITY).is_err());
    assert!(lens.restore(0., f64::NAN, 1.5).is_err());
    assert!(lens.fit(3.).is_err());
}
