use super::*;
use puck_dial::regions::{Bounds, Region, viewport::Aperture};
const ID: Identity = Identity {
    config: 1,
    asset: 1,
    device: Device::Receiver,
};
const C: Point = Point { x: 233, y: 233 };
fn install(p: &mut Panel) -> u32 {
    use puck_policy::bindings::Action;
    let config = p.configure([true, false, false, false]).unwrap();
    let mut map = Map::new(Device::Receiver, puck_policy::routing::Mode::IpOnly);
    assert_eq!(
        map.add(Action::Key, "accept", "Select", "select", true, false),
        Some(0)
    );
    assert!(p.install(config, map));
    config
}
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
fn geometry() -> Arc<IndexedLayout> {
    Arc::new(
        IndexedLayout::new(
            466,
            1400,
            &[Region { id: 1, end: 4 }],
            vec![
                Point { x: 160, y: 50 },
                Point { x: 310, y: 50 },
                Point { x: 310, y: 200 },
                Point { x: 160, y: 200 },
            ],
        )
        .unwrap(),
    )
}

fn event(edge: Edge, point: Point) -> Sample {
    Sample {
        edge,
        point,
        notice: false,
    }
}

impl Panel {
    fn input(&mut self, id: Identity, s: Sample) -> Result<Response, Error> {
        let mut outline = [Point::default(); puck_dial::regions::MAX_VERTICES];
        self.contacts(
            id,
            s.notice,
            &[ContactSample::new(s.edge, s.point)],
            &mut outline,
        )
        .map(|(response, _)| response)
    }
}

#[test]
fn whole_contact_batch_commits_once_and_returns_only_visible_damage() {
    let mut panel = Panel::default();
    install(&mut panel);
    panel
        .open(ID.config, ID.device, layout(), geometry())
        .unwrap();
    let down = ContactSample::new(Edge::Down, C);
    let up = ContactSample::new(Edge::Up, C);
    let mut outline = [Point::default(); 4];
    let apply =
        |p: &mut Panel, batch: &[ContactSample], out: &mut [_]| p.contacts(ID, false, batch, out);
    for batch in [
        &[
            down,
            ContactSample::new(Edge::Move, Point { x: i32::MAX, y: 0 }),
        ][..],
        &[down; MAX_CONTACTS + 1],
        &[],
    ] {
        assert!(apply(&mut panel, batch, &mut outline).is_err());
        assert_eq!(panel.input(ID, event(Edge::Up, C)).unwrap().button, None);
    }
    assert!(apply(&mut panel, &[down, up], &mut outline[..3]).is_err());
    assert_eq!(panel.take(ID), None);
    let (r, mark) = apply(&mut panel, &[down, up], &mut outline).unwrap();
    let mark = mark.unwrap();
    assert_eq!(r.highlight, Some(0));
    assert_eq!(mark.count, 4);
    assert!(
        mark.bounds.left < C.x
            && C.x < mark.bounds.right
            && mark.bounds.top < C.y
            && C.y < mark.bounds.bottom
    );
    assert_eq!(panel.take(ID), Some(0));
    assert_eq!(panel.take(ID), None);
    let lost = ContactSample::new(Edge::Lost, C);
    let drag = ContactSample::new(Edge::Move, Point { x: 222, y: 201 });
    let (r, mark) = apply(&mut panel, &[down, drag, up], &mut outline).unwrap();
    assert!(r.changed && r.dismiss && r.button.is_none() && mark.is_none());
    let (r, mark) = apply(&mut panel, &[down, up, lost], &mut outline).unwrap();
    assert!(!r.held && r.button.is_none() && mark.is_none());
    let back = Point { x: 137, y: 77 };
    let (r, mark) = apply(
        &mut panel,
        &[
            ContactSample::new(Edge::Down, back),
            ContactSample::new(Edge::Up, back),
            down,
            up,
        ],
        &mut outline,
    )
    .unwrap();
    assert!(r.back && mark.is_none() && r.button.is_none() && !r.held);
    assert_eq!(panel.take(ID), None);
}

#[test]
fn overlay_and_asset_are_immutable_through_contact() {
    let mut p = Panel::default();
    assert_eq!(install(&mut p), ID.config);
    assert_eq!(
        p.open(ID.config, ID.device, layout(), geometry())
            .unwrap()
            .id
            .asset,
        ID.asset
    );
    let press = event(Edge::Down, C);
    let release = event(Edge::Up, C);
    assert_eq!(p.input(ID, press).unwrap().highlight, Some(0));
    assert_eq!(p.input(ID, release).unwrap().button, Some(0));
    assert_eq!(p.take(ID), Some(0));
    assert_eq!(p.take(ID), None);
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
        None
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
    assert!(p.open(ID.config, Device::Tv, layout(), geometry()).is_err());
    let newer = Identity { asset: 2, ..ID };
    assert_eq!(
        p.open(newer.config, newer.device, layout(), geometry())
            .unwrap()
            .id
            .asset,
        newer.asset
    );
    assert!(p.input(ID, release).is_err());
    assert_eq!(p.input(newer, release).unwrap().button, None);
}

#[test]
fn pan_clamps_and_cancel_discards_tap() {
    let mut p = Panel::default();
    assert_eq!(install(&mut p), ID.config);
    assert_eq!(
        p.open(ID.config, ID.device, layout(), geometry())
            .unwrap()
            .id
            .asset,
        ID.asset
    );
    p.input(ID, event(Edge::Down, C)).unwrap();
    let m = p
        .input(ID, event(Edge::Move, Point { x: -400, y: -1900 }))
        .unwrap();
    assert!(m.changed && m.held && m.highlight.is_none());
    assert_eq!(m.view.origin, m.view.min);
    assert_eq!(p.input(ID, event(Edge::Up, C)).unwrap().button, None);
    let zoom = Point { x: 329, y: 77 };
    for z in [1.5, 2., 1.] {
        p.input(ID, event(Edge::Down, zoom)).unwrap();
        assert_eq!(p.input(ID, event(Edge::Up, zoom)).unwrap().view.zoom, z);
    }
    p.input(ID, event(Edge::Down, C)).unwrap();
    p.adjust(ID, Adjustment::Turn(1)).unwrap();
    assert_eq!(p.input(ID, event(Edge::Up, C)).unwrap().button, None);
    let back = Point { x: 137, y: 77 };
    p.input(ID, event(Edge::Down, back)).unwrap();
    assert!(p.input(ID, event(Edge::Up, back)).unwrap().back);
    p.input(ID, event(Edge::Down, C)).unwrap();
    let restored = p.adjust(ID, Adjustment::Restore(0.5, 0.65, 1.2)).unwrap();
    assert!(!restored.changed && !restored.held);
    assert_eq!(p.input(ID, event(Edge::Up, C)).unwrap().button, None);
    p.close(ID).unwrap();
    let next = Identity { asset: 2, ..ID };
    assert_eq!(
        p.open(next.config, next.device, layout(), geometry())
            .unwrap()
            .view,
        restored.view
    );
    p.close(next).unwrap();
    let config = install(&mut p);
    assert!(p.open(ID.config, ID.device, layout(), geometry()).is_err());
    let fresh = p.open(config, ID.device, layout(), geometry()).unwrap();
    assert_eq!(fresh.view.zoom, 1.);
    assert_eq!(fresh.id.asset, 3);
}

#[test]
fn mismatched_layout_or_permission_cannot_consume_a_later_release() {
    let mut p = Panel::default();
    install(&mut p);
    let extra = IndexedLayout::new(
        466,
        1400,
        &[Region { id: 1, end: 3 }, Region { id: 2, end: 6 }],
        vec![
            Point { x: 0, y: 0 },
            Point { x: 12, y: 0 },
            Point { x: 0, y: 12 },
            Point { x: 16, y: 0 },
            Point { x: 28, y: 0 },
            Point { x: 16, y: 12 },
        ],
    )
    .unwrap();
    assert!(
        p.open(ID.config, ID.device, layout(), Arc::new(extra))
            .is_err()
    );
    p.open(ID.config, ID.device, layout(), geometry()).unwrap();
    assert!(p.configure([true; 4]).is_none());
    for (role, expected) in [(Device::Tv, None), (ID.device, Some(0))] {
        p.input(ID, event(Edge::Down, C)).unwrap();
        p.input(ID, event(Edge::Up, C)).unwrap();
        assert_eq!(
            p.take(Identity {
                asset: ID.asset + 1,
                device: role,
                ..ID
            }),
            None
        );
        assert_eq!(p.take(Identity { device: role, ..ID }), expected);
        assert_eq!(p.take(ID), None);
    }
    p.input(ID, event(Edge::Down, C)).unwrap();
    p.input(ID, event(Edge::Up, C)).unwrap();
    p.input(ID, event(Edge::Lost, C)).unwrap();
    assert_eq!(p.take(ID), None);
}

#[test]
fn release_checks_the_same_map_and_current_transport_once() {
    let mut panel = Panel::default();
    install(&mut panel);
    panel
        .open(ID.config, ID.device, layout(), geometry())
        .unwrap();
    let api = Available {
        menu: true,
        ..Available::default()
    };
    let tap = |panel: &mut Panel| {
        panel.input(ID, event(Edge::Down, C)).unwrap();
        panel.input(ID, event(Edge::Up, C)).unwrap();
    };
    for (available, busy, expected) in [
        (api, false, Delivery::Api),
        (Available::default(), false, Delivery::NoApi),
        (api, true, Delivery::Busy),
    ] {
        tap(&mut panel);
        let old = Identity {
            asset: ID.asset + 1,
            ..ID
        };
        assert_eq!(panel.release(old, 0, Some(api), false), None);
        assert_eq!(
            panel.release(ID, 0, Some(available), busy),
            Some((Verb::Menu, expected))
        );
        assert_eq!(panel.release(ID, 0, Some(api), false), None);
    }
    for (device, slot, permission) in [
        (ID.device, 0, None),
        (Device::Tv, 0, Some(api)),
        (ID.device, 1, Some(api)),
    ] {
        tap(&mut panel);
        assert_eq!(
            panel.release(Identity { device, ..ID }, slot, permission, false),
            None
        );
        assert_eq!(panel.release(ID, 0, Some(api), false), None);
    }
}
