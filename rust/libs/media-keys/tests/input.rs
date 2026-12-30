use media_keys::*;

#[test]
fn a_switch_only_releases_the_old_link() {
    let mut r = Router::default();
    assert_eq!(r.tap(PLAY_PAUSE), None);
    assert_eq!(r.keypad(PLAY_PAUSE), None);
    r.route(LinkId::new(1));
    assert_eq!(r.keypad(PLAY_PAUSE), None);
    assert_eq!(r.keypad(UP), None);
    for (usage, bit) in [(PLAY_PAUSE, 1), (NEXT, 2), (PREVIOUS, 4)] {
        let [press, release] = r.tap(usage).unwrap();
        assert_eq!(
            press,
            Report {
                link: LinkId::new(1).unwrap(),
                usage
            }
        );
        assert_eq!(payload(press.usage), bit);
        assert_eq!(
            release,
            Report {
                link: LinkId::new(1).unwrap(),
                usage: 0
            }
        );
    }
    assert_eq!(r.keypad(0xe9), None);
    assert!(!r.down());
    assert_eq!(r.keypad(NEXT).unwrap().link.get(), 1);
    assert_eq!(r.route(LinkId::new(1)), None);
    assert_eq!(r.tap(PLAY_PAUSE), None);
    assert_eq!(
        r.route(LinkId::new(2)),
        Some(Report {
            link: LinkId::new(1).unwrap(),
            usage: UP
        })
    );
    assert_eq!(r.keypad(NEXT), None);
    assert_eq!(r.keypad(UP), None);
    assert_eq!(r.keypad(PREVIOUS).unwrap().link.get(), 2);
    assert_eq!(r.route(None).unwrap().link.get(), 2);
    r.route(LinkId::new(2));
    assert_eq!(r.keypad(PREVIOUS), None);
    assert_eq!(r.keypad(UP), None);
    assert_eq!(r.keypad(PLAY_PAUSE).unwrap().link.get(), 2);
    assert_eq!(
        r.keypad(UP),
        Some(Report {
            link: LinkId::new(2).unwrap(),
            usage: UP
        })
    );
}

#[test]
fn delayed_ticks_skip_missed_arrows_and_preserve_the_idle_gap() {
    for arrow in [ARROW_UP, ARROW_DOWN, LEFT, RIGHT] {
        let mut n = Navigation::default();
        n.route(LinkId::new(4));
        assert_eq!(n.press(arrow, 0).unwrap().usage, u16::from(arrow));
        assert_eq!(n.press(LEFT, 1), None);
        for (time, link, value) in [
            (54, 0, 0),
            (55, 4, 0),
            (499, 0, 0),
            (500, 4, arrow),
            (555, 4, 0),
            (679, 0, 0),
            (680, 4, arrow),
            (5000, 4, 0),
            (5000, 0, 0),
            (5124, 0, 0),
            (5125, 4, arrow),
        ] {
            let expected = LinkId::new(link).map(|link| Report {
                link,
                usage: value.into(),
            });
            assert_eq!(n.tick(time), expected);
        }
        assert_eq!(
            n.route(LinkId::new(5)),
            Some(Report {
                link: LinkId::new(4).unwrap(),
                usage: UP
            })
        );
        assert_eq!(n.tick(7000), None);
        for key in [BACK, HOME, SELECT] {
            assert_eq!(n.press(key, 8000).unwrap().link.get(), 5);
            assert_eq!(n.tick(8100).unwrap().link.get(), 5);
            assert_eq!(n.tick(9000), None);
            assert_eq!(n.release(), None);
        }
    }
}

#[test]
fn partial_chord_does_not_press_a_button() {
    for mask in 0..=7 {
        let mut clicker = Clicker::default();
        let key = clicker.change(mask);
        if let Some(code) = key {
            assert_eq!(payload(code), mask);
        } else {
            assert!(!mask.is_power_of_two());
        }
        if mask != 0 {
            assert_eq!(clicker.change(1), None);
        }
        assert_eq!(clicker.change(0), key.map(|_| UP));
        assert_eq!(clicker.change(0), None);
        assert_eq!(clicker.change(4), Some(PREVIOUS));
    }
}

#[test]
fn all_key_slots_and_modifier_combinations() {
    for usage in 0..=255usize {
        let mut words = [0; 4];
        words[usage / 64] = 1u64 << (usage % 64);
        let keys = keyboard(words);
        assert_eq!(keys.ambiguous, (1..=3).contains(&usage));
        assert_eq!(
            keys.usage,
            if usage < 4 || (224..=231).contains(&usage) {
                0
            } else {
                usage as u8
            }
        );
        if keys.usage != 0 {
            words[0] |= if usage == 4 { 1 << 5 } else { 1 << 4 };
            assert!(keyboard(words).ambiguous);
        }
    }
    let clear = KeyboardState::default();
    for modifiers in 0..=255u64 {
        let keys = keyboard([0x10, 0, 0, modifiers << 32]);
        let mut edges = Matcher::default();
        assert_eq!(edges.classify(keys), Press::None);
        edges.classify(clear);
        let folded = (modifiers | modifiers >> 4) & 0xf;
        let expected = match folded {
            0 => Press::Plain,
            1 | 3 | 4 | 6 => Press::Shortcut,
            _ => Press::None,
        };
        assert_eq!(edges.classify(keys), expected);
        assert_eq!(edges.classify(keys), Press::None);
        edges.classify(keyboard([0x30, 0, 0, 0]));
        assert_eq!(edges.classify(keys), Press::None);
        edges.classify(clear);
        assert_eq!(edges.classify(keys), expected);
    }
}

#[test]
fn navigation_ignores_chords_and_reserved_bits() {
    let mut nav = Navigation::default();
    nav.route(LinkId::new(1));
    for key in [0, LEFT | RIGHT, 0x80, 0xff] {
        assert_eq!(nav.press(key, 0), None);
        assert_eq!(nav.release(), None);
    }
    assert!(nav.press(LEFT, 0).is_some());
}
