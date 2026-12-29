use super::*;
use Edge::*;
const MAIN: Surface = Surface {
    page: 5,
    bindings: 77,
    height: 60,
    list: false,
    smooth: false,
    inert: false,
};
const LIST: Surface = Surface {
    height: 57,
    list: true,
    smooth: true,
    ..MAIN
};
fn point(y: i32) -> Point {
    Point { x: 233, y }
}
fn key(_: Point) -> Button {
    Button {
        key: 9,
        ..Default::default()
    }
}
fn apply(c: &mut Contact, s: Surface, e: Edge, y: i32) -> Motion {
    c.handle(s, e, point(y), point(y), 0, key)
}
#[test]
fn clock_update_keeps_tap_but_changed_binding_or_page_cancels() {
    let mut c = Contact::default();
    for (s, want) in [
        (MAIN, 9),
        (
            Surface {
                bindings: 78,
                ..MAIN
            },
            0,
        ),
        (Surface { page: 6, ..MAIN }, 0),
    ] {
        assert_eq!(apply(&mut c, MAIN, Down, 200).pressed, 9);
        assert!(!apply(&mut c, MAIN, Browser, 200).accepted);
        assert_eq!(apply(&mut c, s, Up, 210).key, want);
        assert_eq!(apply(&mut c, MAIN, Up, 210).key, 0);
    }
    apply(&mut c, MAIN, Down, 200);
    apply(&mut c, MAIN, Move, 189);
    assert_eq!(apply(&mut c, MAIN, Up, 200).key, 0);
    apply(&mut c, MAIN, Down, 200);
    apply(&mut c, MAIN, Lost, 200);
    assert_eq!(apply(&mut c, MAIN, Up, 200).key, 0);
}
#[test]
fn contact_feedback_tracks_one_eligible_hold() {
    let mut c = Contact::default();
    let down = apply(&mut c, MAIN, Down, 200);
    assert_eq!((down.pressed, down.key), (9, 0));
    assert_eq!(apply(&mut c, MAIN, Move, 210).pressed, 9);
    assert_eq!(apply(&mut c, MAIN, Move, 211).pressed, 0);
    assert_eq!(apply(&mut c, MAIN, Move, 200).pressed, 0);
    let up = apply(&mut c, MAIN, Up, 200);
    assert_eq!((up.pressed, up.key), (0, 0));

    for changed in [
        Surface { page: 6, ..MAIN },
        Surface {
            bindings: 78,
            ..MAIN
        },
    ] {
        assert_eq!(apply(&mut c, MAIN, Down, 200).pressed, 9);
        assert_eq!(apply(&mut c, changed, Move, 200).pressed, 0);
        assert_eq!(apply(&mut c, MAIN, Up, 200).key, 0);
    }
    apply(&mut c, MAIN, Down, 200);
    assert_eq!(apply(&mut c, MAIN, Lost, 200).pressed, 0);
    assert_eq!(apply(&mut c, MAIN, Browser, 200).pressed, 0);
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
        smooth: false,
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
    assert_eq!(c.handle(LIST, Turn, point(0), point(0), -2, key).pixels, 40);
    assert_eq!(c.handle(MAIN, Turn, point(0), point(0), -2, key).steps, -2);
}
#[test]
fn wake_is_once_and_maintenance_is_local() {
    let mut c = Contact::default();
    let wake = |_| Button {
        key: 7,
        local: false,
        immediate: true,
    };
    assert_eq!(c.handle(MAIN, Down, point(2), point(0), 0, wake).key, 7);
    assert_eq!(apply(&mut c, MAIN, Up, 2), Motion::default());
    let local = |_| Button {
        key: 4,
        local: true,
        immediate: false,
    };
    assert_eq!(
        c.handle(MAIN, Browser, point(110), point(110), 0, local),
        Motion::default()
    );
    assert_eq!(
        c.handle(MAIN, Browser, point(110), point(122), 0, key),
        Motion::default()
    );
    assert_eq!(
        c.handle(LIST, Browser, point(110), point(167), 0, key)
            .pixels,
        -60
    );
    assert!(!apply(&mut c, MAIN, Browser, 0).accepted);
    assert!(!apply(&mut c, MAIN, Browser, i32::MIN).accepted);
}
