use super::*;
use crate::regions::{Bounds, viewport::Aperture};
const ID: Identity = Identity {
    config: 9,
    asset: 1,
    role: 1,
};
const C: Point = Point { x: 233, y: 233 };
fn layout() -> Layout {
    let lens = Lens::new(
        Bounds {
            left: 0,
            right: 466,
            top: 0,
            bottom: 1400,
            smallest_span: 39,
        },
        Point { x: 466, y: 1400 },
        Aperture {
            radius: 233,
            header: 108,
            side: 209,
            margin: 12,
        },
        58,
    )
    .unwrap();
    Layout {
        lens,
        header: 108,
        track: 209,
        back: Zone::Rectangle(Point { x: -96, y: -156 }, 100, 48),
        zoom: Zone::Rectangle(Point { x: 96, y: -156 }, 100, 48),
        banner: Zone::Rectangle(Point::default(), 60, 60),
    }
}
fn event(e: Event, p: Point) -> Sample<'static> {
    Sample {
        event: e,
        point: p,
        notice: false,
        regions: &[Region { id: 1, end: 4 }],
        points: &[
            Point { x: 160, y: 50 },
            Point { x: 310, y: 50 },
            Point { x: 310, y: 200 },
            Point { x: 160, y: 200 },
        ],
    }
}

#[test]
fn overlay_and_asset_are_immutable_through_contact() {
    let mut p = Panel::default();
    p.open(ID, layout()).unwrap();
    let press = event(Event::Down, C);
    let release = event(Event::Up, C);
    assert_eq!(p.input(ID, press).unwrap().highlight, 1);
    assert_eq!(p.input(ID, release).unwrap().button.unwrap().0, 1);
    assert_eq!(p.input(ID, release).unwrap().button, None);
    assert_eq!(
        p.input(
            ID,
            Sample {
                notice: true,
                ..press
            }
        )
        .unwrap()
        .highlight,
        0
    );
    assert_eq!(p.input(ID, release).unwrap().button, None);
    p.input(ID, press).unwrap();
    assert_eq!(
        p.input(
            ID,
            Sample {
                notice: true,
                ..release
            }
        )
        .unwrap()
        .button,
        None
    );
    p.input(ID, press).unwrap();
    p.close(ID).unwrap();
    assert!(p.open(ID, layout()).is_err());
    let newer = Identity { asset: 2, ..ID };
    p.open(newer, layout()).unwrap();
    assert!(p.input(ID, release).is_err());
    assert_eq!(p.input(newer, release).unwrap().button, None);
}

#[test]
fn pan_clamps_and_cancel_discards_tap() {
    let mut p = Panel::default();
    p.open(ID, layout()).unwrap();
    let mut send = |e, v| p.input(ID, event(e, v)).unwrap();
    send(Event::Down, C);
    let m = send(Event::Move, Point { x: -400, y: -1900 });
    assert!(m.changed && m.held && m.highlight == 0);
    assert_eq!(m.view.origin, m.view.min);
    assert_eq!(send(Event::Up, C).button, None);
    let zoom = Point { x: 329, y: 77 };
    for z in [1.5, 2., 1.] {
        send(Event::Down, zoom);
        assert_eq!(send(Event::Up, zoom).view.zoom, z);
    }
    send(Event::Down, C);
    send(Event::Turn(1), C);
    assert_eq!(send(Event::Up, C).button, None);
    let back = Point { x: 137, y: 77 };
    send(Event::Down, back);
    assert!(send(Event::Up, back).back);
    send(Event::Down, C);
    let restored = send(Event::Restore(0.5, 0.65, 1.2), C);
    assert!(!restored.changed && !restored.held);
    assert_eq!(send(Event::Up, C).button, None);
    p.close(ID).unwrap();
    let next = Identity { asset: 2, ..ID };
    assert_eq!(p.open(next, layout()).unwrap().view, restored.view);
    p.close(next).unwrap();
    let replaced = Identity {
        asset: 3,
        config: 11,
        ..ID
    };
    assert_eq!(p.open(replaced, layout()).unwrap().view.zoom, 1.);
}
