use touch_regions::{Bounds, Error, Layout, Point, Projection, Region, hit_prepared};

fn points(pairs: &[(i32, i32)]) -> Vec<Point> {
    pairs.iter().map(|&(x, y)| Point { x, y }).collect()
}

#[test]
fn concavity_winding_and_shared_boundaries() {
    let mut poly = points(&[
        (0, 0),
        (60, 0),
        (60, 60),
        (50, 60),
        (50, 12),
        (10, 12),
        (10, 60),
        (0, 60),
        (12, 14),
        (48, 14),
        (48, 60),
        (12, 60),
        (70, 0),
        (100, 0),
        (100, 50),
        (70, 50),
        (70, 50),
        (100, 50),
        (100, 100),
        (70, 100),
    ]);
    let keys = [
        Region { id: 19, end: 8 },
        Region { id: 2, end: 12 },
        Region { id: 9, end: 16 },
        Region { id: 4, end: 20 },
    ];
    for _ in 0..2 {
        let layout = Layout::new(100, 100, &keys, &poly).unwrap();
        #[cfg(feature = "alloc")]
        let indexed = touch_regions::IndexedLayout::new(100, 100, &keys, poly.clone()).unwrap();
        assert_eq!(
            layout.bounds(),
            Bounds {
                left: 0,
                top: 0,
                right: 100,
                bottom: 100,
                smallest_span: 30
            }
        );
        for (x, y, expected) in [
            (2., 30., Some(19)),
            (29., 28., Some(2)),
            (30., 13., None),
            (30., 12., None),
            (85., 50., None),
            (85., 50.01, Some(4)),
            (85., 49.99, Some(9)),
            (0., 0., None),
            (70., 50., None),
            (f64::NAN, 0., None),
            (0., f64::INFINITY, None),
        ] {
            assert_eq!(layout.hit(x, y), expected);
            #[cfg(feature = "alloc")]
            {
                assert_eq!(indexed.hit(x, y), expected);
                let slot = keys.iter().position(|r| Some(r.id) == expected);
                assert_eq!(indexed.hit_index(x, y), slot);
                assert_eq!(indexed.polygon(0), Some(&poly[..8]));
                assert_eq!(indexed.polygon(keys.len()), None);
            }
            assert_eq!(hit_prepared(&keys, &poly, x, y), Ok(expected));
        }
        poly[..8].reverse();
        poly[8..12].reverse();
    }
}

#[test]
fn overlaps_touching_and_bad_offsets() {
    let first = points(&[(0, 0), (8, 0), (8, 8), (0, 8)]);
    let keys = [Region { id: 3, end: 4 }, Region { id: 6, end: 8 }];
    for other in [
        first.clone(),
        points(&[(4, 0), (8, 4), (4, 8), (0, 4)]),
        points(&[(1, 1), (7, 1), (7, 2), (1, 2)]),
        points(&[(8, 0), (10, 0), (10, 7), (6, 7)]),
        points(&[(0, 2), (10, 2), (10, 4), (0, 4)]),
    ] {
        let all = [first.clone(), other].concat();
        assert_eq!(
            Layout::new(10, 10, &keys, &all).unwrap_err(),
            Error::Overlap(3, 6)
        );
    }
    let double = first.repeat(2);
    assert_eq!(
        hit_prepared(&keys, &double, 1., 1.),
        Err(Error::Overlap(3, 6))
    );
    let shared = [first.clone(), points(&[(8, 0), (10, 0), (10, 8), (8, 8)])].concat();
    assert!(Layout::new(10, 10, &keys, &shared).is_ok());
    let duplicate = [keys[0], Region { id: 3, end: 8 }];
    assert_eq!(
        Layout::new(10, 10, &duplicate, &shared).unwrap_err(),
        Error::Identifier(3)
    );
    for end in [0, 1, 2, 5, 9, u32::MAX] {
        let wrong = [Region { id: 1, end }];
        assert_eq!(hit_prepared(&wrong, &first, 2., 3.), Err(Error::Offsets));
    }
    assert_eq!(
        Layout::new(8193, 1, &keys, &shared).unwrap_err(),
        Error::Extent
    );
    assert_eq!(
        Layout::new(9, 9, &keys, &shared).unwrap_err(),
        Error::Extent
    );
    assert_eq!(Layout::new(10, 10, &[], &[]).unwrap_err(), Error::Count);
}

#[test]
fn self_intersection_backtracking_and_degeneracy() {
    for q in [
        &[(0, 0), (1, 1), (2, 2)][..],
        &[(0, 0), (8, 8), (0, 8), (8, 0)],
        &[(0, 0), (2, 0), (2, 2), (2, 2), (0, 2)],
        &[(0, 0), (8, 0), (8, 8), (4, 0), (0, 8)],
        &[(0, 0), (8, 0), (6, 0), (8, 8), (0, 8)],
        &[(0, 0), (8, 0), (0, 8), (0, 0)],
    ] {
        let ids = [Region {
            id: 1,
            end: q.len() as u32,
        }];
        assert_eq!(
            Layout::new(8, 8, &ids, &points(q)).unwrap_err(),
            Error::Invalid(1)
        );
    }
}

#[test]
fn every_vertex_count_and_capacity() {
    for n in 3..=65 {
        let mut poly: Vec<_> = (0..n - 2).map(|x| Point { x, y: 0 }).collect();
        poly.extend(points(&[(64, 64), (0, 64)]));
        let key = [Region {
            id: 1,
            end: n as u32,
        }];
        assert_eq!(Layout::new(64, 64, &key, &poly).is_ok(), n <= 64);
    }
    let mut poly = vec![];
    let mut keys = vec![];
    for i in 0..129 {
        poly.extend(points(&[(i, 0), (i + 1, 0), (i + 1, 8192), (i, 8192)]));
        keys.push(Region {
            id: i as u32 + 1,
            end: poly.len() as u32,
        });
    }
    assert_eq!(
        Layout::new(129, 8192, &keys, &poly).unwrap_err(),
        Error::Count
    );
    let layout = Layout::new(128, 8192, &keys[..128], &poly[..512]).unwrap();
    assert_eq!(layout.hit(127.5, 8100.), Some(128));
}

#[test]
fn projection_and_extreme_offsets() {
    for pixels in [24, 36, 48, 233, 466, 699, 932] {
        let origin = Point { x: -701, y: 200 };
        let p = Projection::new(origin, 24, pixels).unwrap();
        for value in 0..=24 {
            let point = Point { x: value, y: value };
            let expected = (f64::from(value) * (f64::from(pixels) / 24.)).round() as i32;
            assert_eq!(
                p.project(point),
                Ok(Point {
                    x: origin.x + expected,
                    y: origin.y + expected
                })
            );
        }
        assert_eq!(p.original(origin), (0., 0.));
    }
    let point = Point { x: 1, y: 1 };
    let p = Projection::new(
        Point {
            x: i32::MAX,
            y: i32::MIN,
        },
        1,
        1,
    )
    .unwrap();
    assert_eq!(p.project(point), Err(Error::Projection));
    assert_eq!(
        p.original(Point {
            x: i32::MIN,
            y: i32::MAX
        }),
        (-4294967295., 4294967295.)
    );
    assert!(Projection::new(point, 0, 1).is_err());
    assert!(Projection::new(point, 1, 0).is_err());
    let huge = Projection::new(Point::default(), 1, i32::MAX).unwrap();
    assert_eq!(
        huge.project(Point { x: 8192, y: 2 }),
        Err(Error::Projection)
    );
    assert_eq!(huge.project(Point { x: -1, y: 0 }), Err(Error::Extent));
}

#[test]
fn projected_outline_handles_negative_bounds_and_limits() {
    use touch_regions::MAX_VERTICES;
    let projection = Projection::new(Point { x: -600, y: -1000 }, 100, 150).unwrap();
    let mut points = [Point { x: 50, y: 20 }; MAX_VERTICES];
    points[0] = Point { x: 1, y: 5 };
    points[1] = Point { x: 83, y: 50 };
    let bounds = projection
        .outline(&points, |ring, bounds| {
            assert_eq!(ring.len(), points.len());
            for (&point, &actual) in points.iter().zip(ring) {
                assert_eq!(projection.project(point), Ok(actual));
            }
            bounds
        })
        .unwrap();
    assert_eq!(
        (bounds.left, bounds.top, bounds.right, bounds.bottom),
        (-598, -992, -475, -925)
    );
    assert_eq!(bounds.smallest_span, 67);
    fn reject(_: &[Point], _: Bounds) {
        panic!("Partial polygon");
    }
    assert_eq!(projection.outline(&points[..2], reject), Err(Error::Count));
    points[MAX_VERTICES - 1].x = -1;
    assert_eq!(projection.outline(&points, reject), Err(Error::Extent));
}
