use super::*;
use media_keys::{LinkId, Matcher, Press, Report};
use player::{Event, Identity, Link, Player};

#[test]
fn clicker_matches_only_its_input_report() {
    use sample::*;
    let mut c = Clicker::default();
    assert_eq!(c.input(CLICKER_ID, &[NEXT]), None);
    assert!(c.open(CLICKER));
    for (id, data, result) in [
        (CLICKER_ID, &[VOLUME][..], None),
        (CLICKER_ID, &[PLAY_PAUSE], Some(media_keys::PLAY_PAUSE)),
        (CLICKER_ID, &[PLAY_PAUSE], None),
        (2, &[0], None),
        (0, &[0], None),
        (CLICKER_ID, &[0, 0], None),
        (CLICKER_ID, &[0], Some(0)),
        (CLICKER_ID, &[0], None),
        (CLICKER_ID, &[PREVIOUS | NEXT], None),
        (CLICKER_ID, &[NEXT], None),
        (CLICKER_ID, &[0], None),
        (CLICKER_ID, &[PREVIOUS], Some(media_keys::PREVIOUS)),
    ] {
        assert_eq!(c.input(id, data), result);
    }
    c.close();
    assert!(!c.ready() && c.input(CLICKER_ID, &[0]).is_none());
    let codes: &[u8] = &[
        0x05, 0x0c, 0x09, 1, 0xa1, 1, 0x15, 0, 0x26, 0xff, 3, 0x19, 0, 0x2a, 0xff, 3, 0x75, 16,
        0x95, 1, 0x81, 0, 0xc0,
    ];
    assert!(c.open(codes));
    assert_eq!(c.input(1, &[0xb5, 0]), None);
    assert_eq!(c.input(0, &[0xb5]), None);
    assert_eq!(c.input(0, &[0xb5, 0]), Some(media_keys::NEXT));
    assert_eq!(c.input(0, &[0, 0]), Some(0));
    assert!(!c.open(&codes[..3]));
    assert_eq!(c.input(0, &[0xb5, 0]), None);
    assert!(!c.open(&[
        0x05, 1, 0x09, 6, 0xa1, 1, 0x05, 7, 0x09, 4, 0x15, 0, 0x25, 1, 0x75, 1, 0x95, 1, 0x81, 2,
        0xc0
    ]));
    assert!(!c.open(&[
        0x77, 0xff, 0xff, 0xff, 0xff, 0x97, 0xff, 0xff, 0xff, 0xff, 0x81, 2
    ]));
}

#[test]
fn keyboard_modifier_rollover_and_reordered_slots() {
    let mut k = Keyboard::default();
    let mut matcher = Matcher::default();
    assert!(k.open(sample::KEYBOARD));
    let steps = [
        (0, 0, 0, false),
        (1, 0, 0, false),
        (1, 0x36, 0, true),
        (1, 0, 0x36, false),
        (0, 0x36, 0, false),
        (1, 0x36, 0, false),
        (1, 0, 0, false),
        (1, 0x1e, 0, true),
        (1, 0, 0, false),
        (16, 0x36, 0, true),
        (0, 0, 0, false),
        (0, 0x1e, 0, false),
        (1, 0x1e, 0, false),
        (0, 0, 0, false),
        (1 | 4, 0x1e, 0, false),
        (1, 0x1e, 0, false),
        (0, 0, 0, false),
        (1 | 8, 0x1e, 0, false),
        (0, 0, 0, false),
        (4 | 2, 0x36, 0, true),
        (0, 0, 0, false),
        (1, 0x1e, 0x36, false),
        (1, 0x36, 0, false),
        (1, 0, 0, false),
        (1, 0x1e, 0, false),
        (0, 0, 0, false),
        (1, 1, 0, false),
        (1, 0x1e, 0, false),
        (0, 0, 0, false),
        (1, 0x1e, 0, true),
    ];
    for (i, (mods, a, b, expected)) in steps.into_iter().enumerate() {
        let state = k.input(0, &[mods, 0, a, b, 0, 0, 0, 0]).unwrap();
        assert_eq!(
            matcher.classify(state) == Press::Shortcut,
            expected,
            "step {i}"
        );
    }
    k.close();
    matcher.reset();
    assert!(k.input(0, &[0; 8]).is_none());
    assert!(k.open(sample::BITMAP));
    let mut bits = [0; 14];
    bits[0] = 16;
    bits[1 + 30 / 8] = 1 << (30 % 8);
    let keys = k.input(3, &bits).unwrap();
    assert!(keys.ctrl && keys.usage == 30 && matcher.classify(keys) == Press::None);
    for (id, n) in [(0, 14), (2, 14), (7, 1), (3, 13)] {
        assert!(k.input(id, &[0; 14][..n]).is_none());
    }
    assert_eq!(matcher.classify(k.input(3, &[0; 14]).unwrap()), Press::None);
    assert_eq!(
        matcher.classify(k.input(3, &bits).unwrap()),
        Press::Shortcut
    );
    bits[1 + 30 / 8] = 0;
    assert_eq!(matcher.classify(k.input(3, &bits).unwrap()), Press::None);
    bits[0] = 3;
    bits[1 + 54 / 8] = 1 << (54 % 8);
    let keys = k.input(3, &bits).unwrap();
    assert!(
        keys.ctrl && keys.shift && keys.usage == 54 && matcher.classify(keys) == Press::Shortcut
    );
    assert!(!k.open(&sample::KEYBOARD[..3]) && k.input(3, &bits).is_none());
}

#[test]
fn subscriptions_wait_for_identity_and_release_once() {
    const PEER: Identity = Identity {
        kind: 0,
        address: [1; 6],
    };
    #[derive(Default)]
    struct Mock {
        bond: bool,
        fail: bool,
        bytes: Vec<u8>,
    }
    impl Link for Mock {
        fn trusted(&self, handle: u16, identity: Identity) -> bool {
            self.bond && handle == 0 && identity == PEER
        }
        fn notify(&mut self, handle: u16, attr: u16, v: u8) -> bool {
            assert_eq!((handle, attr), (0, 8));
            if self.fail {
                return false;
            }
            self.bytes.push(v);
            true
        }
    }
    let mut mock = Mock::default();
    let mut p = Player::new(LinkId::new(4).unwrap(), 0, 8, PEER, MEDIA_ID);
    p.event(
        &mut mock,
        Event::Subscribe {
            handle: 0,
            attribute: 8,
            enabled: true,
        },
    );
    assert_eq!(p.ready(), None);
    mock.bond = true;
    p.event(&mut mock, Event::Resolved(0));
    assert_eq!(p.ready(), LinkId::new(4));
    let r = Report {
        link: LinkId::new(4).unwrap(),
        usage: media_keys::PLAY_PAUSE,
    };
    assert!(!p.navigation(&mut mock, r));
    assert!(!p.media(
        &mut mock,
        Report {
            link: LinkId::new(3).unwrap(),
            ..r
        }
    ));
    assert!(!p.media(&mut mock, Report { usage: 0xe9, ..r }));
    assert!(p.media(&mut mock, r));
    p.event(
        &mut mock,
        Event::Encryption {
            handle: 0,
            ok: true,
        },
    );
    assert_eq!(mock.bytes, [0, 1]);
    mock.fail = true;
    assert!(!p.media(&mut mock, r));
    assert_eq!(p.ready(), None);
    mock.fail = false;
    p.event(&mut mock, Event::Resolved(0));
    p.event(&mut mock, Event::Disconnect(0));
    p.event(&mut mock, Event::Resolved(0));
    assert_eq!(p.ready(), None);
    assert_eq!(mock.bytes, [0, 1, 0]);
}

#[test]
fn output_map_and_key_routing() {
    use media_keys::*;
    let mut reader = super::Clicker::default();
    assert!(reader.open(REPORT_MAP));
    let mut r = Router::default();
    assert_eq!(r.tap(PLAY_PAUSE), None);
    assert_eq!(r.keypad(PLAY_PAUSE), None);
    assert_eq!(r.route(LinkId::new(1)), None);
    assert_eq!(r.keypad(PLAY_PAUSE), None);
    assert_eq!(r.keypad(UP), None);
    for key in [PLAY_PAUSE, NEXT, PREVIOUS] {
        for v in r.tap(key).unwrap() {
            assert_eq!(v.link.get(), 1);
            assert_eq!(reader.input(MEDIA_ID, &[payload(v.usage)]), Some(v.usage));
        }
    }
    assert_eq!(r.tap(UP), None);
    assert_eq!(r.keypad(0xe9), None);
    assert!(!r.down());
    assert_eq!(payload(r.keypad(NEXT).unwrap().usage), 2);
    assert_eq!(r.keypad(NEXT), None);
    assert_eq!(r.route(LinkId::new(1)), None);
    assert_eq!(r.tap(PLAY_PAUSE), None);
    assert_eq!(
        r.route(LinkId::new(2)),
        Some(Report {
            link: LinkId::new(1).unwrap(),
            usage: 0
        })
    );
    assert_eq!(r.keypad(NEXT), None);
    assert_eq!(r.keypad(UP), None);
    assert_eq!(r.keypad(PREVIOUS).unwrap().link.get(), 2);
    assert_eq!(r.route(None).unwrap().link.get(), 2);
    assert_eq!(r.route(LinkId::new(2)), None);
    assert_eq!(r.keypad(PREVIOUS), None);
    assert_eq!(r.keypad(UP), None);
    assert_eq!(r.keypad(PLAY_PAUSE).unwrap().link.get(), 2);
    assert_eq!(
        r.keypad(UP),
        Some(Report {
            link: LinkId::new(2).unwrap(),
            usage: 0
        })
    );
    assert_eq!(r.keypad(UP), None);
    assert!(!r.down());
    assert_eq!(r.tap(PLAY_PAUSE).unwrap()[0].link.get(), 2);
}

#[test]
fn navigation_drops_late_repeats() {
    use media_keys::*;
    let mut n = Navigation::default();
    assert_eq!(n.press(RIGHT, 0), None);
    assert_eq!(n.route(LinkId::new(4)), None);
    assert_eq!(n.press(RIGHT, 0).unwrap().usage, 8);
    assert_eq!(n.press(RIGHT, 1), None);
    assert_eq!(n.press(LEFT, 2), None);
    for (at, link, usage) in [
        (54, 0, 0),
        (55, 4, 0),
        (499, 0, 0),
        (500, 4, 8),
        (555, 4, 0),
        (679, 0, 0),
        (680, 4, 8),
        (5000, 4, 0),
        (5000, 0, 0),
        (5124, 0, 0),
        (5125, 4, 8),
    ] {
        assert_eq!(
            n.tick(at),
            LinkId::new(link).map(|link| Report { link, usage })
        );
    }
    assert_eq!(
        n.route(LinkId::new(5)),
        Some(Report {
            link: LinkId::new(4).unwrap(),
            usage: 0
        })
    );
    assert_eq!(n.tick(7000), None);
    assert_eq!(n.release(), None);
    for key in [BACK, HOME, SELECT] {
        assert_eq!(n.press(key, 8000).unwrap().link.get(), 5);
        assert_eq!(n.tick(8100).unwrap().link.get(), 5);
        assert_eq!(n.tick(9000), None);
        assert_eq!(n.release(), None);
    }
    assert_eq!(n.press(ARROW_DOWN, 10000).unwrap().usage, 2);
    assert_eq!(n.release().unwrap().link.get(), 5);
    assert_eq!(n.tick(11000), None);
    assert_eq!(n.press(ARROW_UP, 11000).unwrap().link.get(), 5);
    assert_eq!(n.route(None).unwrap().link.get(), 5);
    assert_eq!(n.route(LinkId::new(6)), None);
    assert_eq!(n.release(), None);
}

#[test]
fn report_numbers_are_local_to_the_peer() {
    let mut selected = Clicker::default();
    let mut other = Clicker::default();
    let mut keyboard = Keyboard::default();
    assert!(selected.open(sample::CLICKER));
    assert!(other.open(sample::BITMAP));
    assert!(keyboard.open(sample::BITMAP));
    assert_eq!(selected.input(7, &[1]), None);
    assert_eq!(other.input(7, &[1]), Some(media_keys::PLAY_PAUSE));
    assert_eq!(keyboard.input(7, &[1]), None);
}

#[test]
fn outgoing_media_and_navigation_bits_have_independent_consumer_usages() {
    use media_keys::*;
    let inputs = sample::inputs(REPORT_MAP).unwrap();
    assert_eq!(inputs.len(), 2);
    let mut router = Router::default();
    router.route(LinkId::new(1));
    let mut navigation = Navigation::default();
    navigation.route(LinkId::new(2));
    let check = |id, press: u8, release: u8, usage: u32| {
        let map = inputs.iter().find(|r| r.id == id).unwrap();
        assert_eq!(map.bytes, 1);
        assert_eq!(map.application, Some(0xc0001));
        assert_eq!(press.count_ones(), 1);
        assert_eq!(
            map.usages[press.trailing_zeros() as usize],
            0xc0000u32 | usage
        );
        assert_eq!(release, 0);
    };
    for (key, usage) in [(PLAY_PAUSE, 0xcd), (NEXT, 0xb5), (PREVIOUS, 0xb6)] {
        let [down, up] = router.tap(key).unwrap();
        check(MEDIA_ID, payload(down.usage), payload(up.usage), usage);
    }
    for (key, usage) in [
        (ARROW_UP, 0x42),
        (ARROW_DOWN, 0x43),
        (LEFT, 0x44),
        (RIGHT, 0x45),
        (SELECT, 0x41),
        (BACK, 0x224),
        (HOME, 0x223),
    ] {
        let press = navigation.press(key, 0).unwrap();
        check(
            NAVIGATION_ID,
            press.usage as u8,
            navigation.release().unwrap().usage as u8,
            usage,
        );
    }
}
