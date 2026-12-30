use super::*;
use Edge::*;
const MAIN: Surface = Surface {
    page: 5,
    bindings: 77,
    scroll: None,
    inert: false,
};
const LIST: Surface = Surface {
    scroll: Some(Scroll {
        height: 57,
        smooth: true,
    }),
    ..MAIN
};
fn point(y: i32) -> Point {
    Point { x: 233, y }
}
fn key(_: Point) -> Button {
    Button {
        key: Key::Mute,
        ..Default::default()
    }
}
fn apply(c: &mut Contact, s: Surface, e: Edge, y: i32) -> Motion {
    c.pointer(s, e, point(y), key)
}
#[test]
fn clock_update_keeps_tap_but_changed_binding_or_page_cancels() {
    let mut c = Contact::default();
    for (s, want) in [
        (MAIN, Key::Mute),
        (
            Surface {
                bindings: 78,
                ..MAIN
            },
            Key::None,
        ),
        (Surface { page: 6, ..MAIN }, Key::None),
    ] {
        assert_eq!(apply(&mut c, MAIN, Down, 200).pressed, Key::Mute);
        assert!(!c.browser(MAIN, point(200), point(200), key).accepted);
        assert_eq!(apply(&mut c, s, Up, 210).key, want);
        assert_eq!(apply(&mut c, MAIN, Up, 210).key, Key::None);
    }
    apply(&mut c, MAIN, Down, 200);
    apply(&mut c, MAIN, Move, 189);
    assert_eq!(apply(&mut c, MAIN, Up, 200).key, Key::None);
    apply(&mut c, MAIN, Down, 200);
    apply(&mut c, MAIN, Lost, 200);
    assert_eq!(apply(&mut c, MAIN, Up, 200).key, Key::None);
}
#[test]
fn contact_feedback_tracks_one_eligible_hold() {
    let mut c = Contact::default();
    let down = apply(&mut c, MAIN, Down, 200);
    assert_eq!((down.pressed, down.key), (Key::Mute, Key::None));
    assert_eq!(apply(&mut c, MAIN, Move, 210).pressed, Key::Mute);
    assert_eq!(apply(&mut c, MAIN, Move, 211).pressed, Key::None);
    assert_eq!(apply(&mut c, MAIN, Move, 200).pressed, Key::None);
    let up = apply(&mut c, MAIN, Up, 200);
    assert_eq!((up.pressed, up.key), (Key::None, Key::None));

    for changed in [
        Surface { page: 6, ..MAIN },
        Surface {
            bindings: 78,
            ..MAIN
        },
    ] {
        assert_eq!(apply(&mut c, MAIN, Down, 200).pressed, Key::Mute);
        assert_eq!(apply(&mut c, changed, Move, 200).pressed, Key::None);
        assert_eq!(apply(&mut c, MAIN, Up, 200).key, Key::None);
    }
    apply(&mut c, MAIN, Down, 200);
    assert_eq!(apply(&mut c, MAIN, Lost, 200).pressed, Key::None);
    assert_eq!(
        c.browser(MAIN, point(200), point(200), key).pressed,
        Key::None
    );
}

#[test]
fn scroll_keeps_fractions_and_cannot_turn_into_a_tap() {
    let mut c = Contact::default();
    apply(&mut c, LIST, Down, 200);
    assert_eq!(apply(&mut c, LIST, Move, 190).pixels, 0);
    assert_eq!(apply(&mut c, LIST, Move, 179).pixels, 22);
    assert_eq!(
        apply(
            &mut c,
            Surface {
                bindings: 81,
                ..LIST
            },
            Move,
            143
        )
        .pixels,
        38
    );
    assert_eq!(apply(&mut c, LIST, Up, 200).pixels, -60);
    let page = Surface {
        scroll: Some(Scroll {
            height: 57,
            smooth: false,
        }),
        ..LIST
    };
    apply(&mut c, page, Down, 300);
    assert_eq!(apply(&mut c, page, Move, 178).rows, -3);
    assert_eq!(apply(&mut c, page, Up, 300).rows, 3);
    apply(&mut c, page, Down, 300);
    assert_eq!(
        apply(&mut c, Surface { page: 9, ..page }, Up, 100),
        Motion::default()
    );
    assert_eq!(c.turn(LIST, -2).pixels, 40);
    assert_eq!(c.turn(MAIN, -2).steps, -2);
}
#[test]
fn wake_is_once_and_maintenance_is_local() {
    let mut c = Contact::default();
    let wake = |_| Button {
        key: Key::Wake,
        activation: Activation::Immediate,
    };
    assert_eq!(c.pointer(MAIN, Down, point(2), wake).key, Key::Wake);
    assert_eq!(apply(&mut c, MAIN, Up, 2), Motion::default());
    let local = |_| Button {
        key: Key::Off,
        activation: Activation::LocalOnly,
    };
    assert_eq!(
        c.browser(MAIN, point(110), point(110), local),
        Motion::default()
    );
    assert_eq!(
        c.browser(MAIN, point(110), point(122), key),
        Motion::default()
    );
    assert_eq!(c.browser(LIST, point(110), point(167), key).pixels, -60);
    assert!(!c.browser(MAIN, point(0), point(0), key).accepted);
    assert!(
        !c.browser(MAIN, point(i32::MIN), point(i32::MIN), key)
            .accepted
    );
}

#[test]
fn detents_cancel_a_list_selection_without_stealing_the_contact() {
    let mut c = Contact::default();
    apply(&mut c, LIST, Down, 210);
    assert_eq!(c.turn(LIST, 1).pixels, -20);
    assert_eq!(
        c.browser(LIST, point(210), point(210), key),
        Motion::default()
    );
    assert_eq!(apply(&mut c, LIST, Up, 210).key, Key::None);
    assert_eq!(c.browser(LIST, point(210), point(210), key).key, Key::Mute);
    let inert = Surface {
        inert: true,
        ..LIST
    };
    apply(&mut c, inert, Down, 210);
    assert_eq!(c.turn(inert, -1), Motion::default());
    assert_eq!(apply(&mut c, inert, Up, 210).key, Key::Mute);
}

#[test]
fn small_movements_across_the_glass_edge_cannot_release_a_key() {
    let mut c = Contact::default();
    let start = point(3);
    let outside = point(-1);
    assert!(inside(start) && !inside(outside));
    assert!(!moved(start, outside));
    assert!(!c.browser(MAIN, start, outside, key).accepted);
    assert_eq!(c.pointer(MAIN, Down, start, key).pressed, Key::Mute);
    assert_eq!(c.pointer(MAIN, Up, outside, key).key, Key::None);
}
