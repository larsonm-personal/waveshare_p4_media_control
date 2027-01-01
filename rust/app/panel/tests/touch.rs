//! Independently classify every pixel, including the band just outside the
//! glass. Production uses integer sectors. This reference uses trigonometry.
use puck_dial::model::*;
use puck_panel::{Edge, PageProbe, Point, TouchSurface};

fn sweep(face: &Face, reference: impl Fn(i32, i32) -> Key) {
    let probe = PageProbe::new(face).unwrap();
    for y in -1..=466 {
        for x in -1..=466 {
            let (dx, dy) = (x - 233, y - 233);
            let expected = if dx * dx + dy * dy >= 233 * 233 {
                Key::None
            } else {
                reference(dx, dy)
            };
            assert_eq!(probe.at(x, y), expected, "{:?} at ({x},{y})", face.view);
        }
    }
}

fn rect(Rect(cx, cy, w, h): Rect, x: i32, y: i32) -> bool {
    (x - cx).abs() < w / 2 && (y - cy).abs() < h / 2
}

fn ring(layout: &RingRegions, center: Key, keys: [Key; 4], x: i32, y: i32) -> Key {
    let d = x * x + y * y;
    if d < layout.center * layout.center {
        return center;
    }
    let angle = (x as f64).atan2(-y as f64).to_degrees().rem_euclid(360.0);
    for (Sector(inner, outer, start, end), key) in layout.sectors.into_iter().zip(keys) {
        let (a, b) = (f64::from(start), f64::from(end));
        let inside = if start > end {
            angle >= a || angle < b
        } else {
            angle >= a && angle < b
        };
        if key != Key::None && inside && (inner * inner..outer * outer).contains(&d) {
            return key;
        }
    }
    Key::None
}

fn enabled() -> Face {
    Face {
        controls: Controls {
            volume: true,
            navigation: true,
            playback: true,
        },
        ..Face::default()
    }
}

#[test]
fn rotating_boundaries_and_gaps() {
    let mut face = enabled();
    let map = PageProbe::new(&face).unwrap();
    for (x, y, k) in [
        (233, 233, Key::Play),
        (233 + HUB, 233, Key::Next),
        (233 + HUB - 1, 233, Key::Play),
        (123, 123, Key::Mute),
        (343, 123, Key::Next),
        (233, 410, Key::Scenes),
        (1, 233, Key::Previous),
        (0, 233, Key::None),
    ] {
        assert_eq!(map.at(x, y), k);
    }
    let dial = &face.pages.home;
    sweep(&face, |x, y| {
        ring(&dial.regions, dial.center, dial.ring, x, y)
    });
    let pages = face.pages_mut();
    pages.home.regions = RingRegions {
        center: 65,
        sectors: [
            Sector(125, 233, 271, 13),
            Sector(105, 232, 13, 111),
            Sector(65, 233, 140, 200),
            Sector(93, 215, 242, 271),
        ],
    };
    pages.remote_button = Rect(56, -152, 111, 43);
    face.handsets[1] = true;
    let dial = &face.pages.home;
    sweep(&face, |x, y| {
        if rect(face.pages.remote_button, x, y) {
            return Key::FullRemote;
        }
        ring(&dial.regions, dial.center, dial.ring, x, y)
    });
    face.view = View::Scenes;
    face.can_turn_off = true;
    for tile in &mut face.scene_tiles {
        tile.label = "Movie".into();
    }
    let tiles = &face.pages.scenes;
    sweep(&face, |x, y| {
        if rect(tiles.top_bar, x, y) {
            return Key::Home;
        }
        if rect(tiles.bottom_bar, x, y) {
            return Key::Settings;
        }
        ring(&tiles.regions, Key::Off, tiles.tiles, x, y)
    });
}

#[test]
fn keypad_uses_independent_navigation_and_transport_grants() {
    let mut face = enabled();
    face.view = View::Keypad;
    face.player_filter.block(Key::NavBack);
    for playback in [false, true] {
        face.controls.navigation = !playback;
        face.controls.playback = playback;
        let pad = &face.pages.keypad;
        sweep(&face, |x, y| {
            for (key, Circle(a, b, r)) in pad.keys.into_iter().zip(pad.regions.circles) {
                if (x - a).pow(2) + (y - b).pow(2) <= r * r {
                    let chapter = matches!(key, Key::Previous | Key::Next);
                    return if chapter == playback && key != Key::NavBack {
                        key
                    } else {
                        Key::None
                    };
                }
            }
            if rect(pad.regions.done, x, y) {
                return Key::Home;
            }
            if playback && rect(pad.regions.transport, x, y) {
                return Key::Play;
            }
            Key::None
        });
    }
}

fn pairing() -> Face {
    let mut face = Face {
        view: View::Pairing,
        list: ListWindow::new(5),
        ..Default::default()
    };
    face.choices.title = "Choose".into();
    face.choices.rows = vec![Row::new("Display", "", true); 5];
    face.choices.rows[2].id = "one".into();
    face
}

#[test]
fn scrolled_and_clipped_rows_and_wake() {
    let mut face = pairing();
    face.choices.rows[2].opens = false;
    let slot = face.menu_source() as usize;
    let list = ListGeometry {
        y: -8,
        width: 315,
        height: 57,
        ..Default::default()
    };
    face.pages_mut().layout.menus[slot].geometry = list;
    for units in [0, 2, 33, 59] {
        face.list.set(units);
        let offset = units * 57 / 60;
        sweep(&face, |x, y| {
            if rect(list.exit, x, y) {
                return Key::Back;
            }
            if !(-157..157).contains(&x) || !(-122..106).contains(&y) {
                return Key::None;
            }
            [Key::Row1, Key::Row2, Key::None, Key::Row4, Key::Row5]
                [((y + 122 + offset) / 57) as usize]
        });
    }
    face.screen = Screen::Dark;
    sweep(&face, |_, _| Key::Wake);
}

#[test]
fn an_opening_press_never_confirms_a_reset_even_between_rows() {
    let mut face = Face {
        view: View::Settings,
        restore: Restore::Ready,
        display_save: DisplaySave::Saved,
        has_pairing: true,
        has_switches: true,
        has_shortcuts: true,
        has_remotes: true,
        ..Default::default()
    };
    face.pages_mut().layout.settings.list.geometry.height = 57;
    for restore_at in 0..SECTION_KEYS.len() {
        let mut sections = SECTION_KEYS;
        sections.swap(restore_at, SECTION_KEYS.len() - 1);
        face.pages_mut().settings.sections = sections;
        face.sync_settings();
        let mut checked = 0;
        for units in 0..=face.list.limit() {
            face.list.set(units);
            face.restore = Restore::Ready;
            let before = PageProbe::new(&face).unwrap();
            face.restore = Restore::Confirm;
            let after = PageProbe::new(&face).unwrap();
            let mut confirmation_height = 0;
            for y in 119..347 {
                let opens = before.at(233, y) == Key::RestoreDefaults;
                let confirms = after.at(233, y) == Key::ConfirmDefaults;
                assert!(
                    !(opens && confirms),
                    "section {restore_at}, scroll {units}, y {y}"
                );
                checked += usize::from(opens);
                confirmation_height += usize::from(confirms);
                assert_ne!(before.at(233, y), Key::SaveDisplay);
            }
            assert_eq!(confirmation_height, 57);
        }
        assert!(checked > 0);
    }
}

fn center(surface: &mut TouchSurface, edge: Edge) -> Key {
    let p = Point { x: 233, y: 233 };
    surface.pointer(edge, p).key
}

#[test]
fn release_refers_to_the_original_assignment() {
    let mut surface = TouchSurface::default();
    let mut face = enabled();
    face.home_scene = Some("first".into());
    surface.controls(&face).unwrap();
    assert_eq!(center(&mut surface, Edge::Down), Key::None);
    face.home_scene = Some("another".into());
    surface.controls(&face).unwrap();
    assert_eq!(center(&mut surface, Edge::Up), Key::None);
    center(&mut surface, Edge::Down);
    face.notice = "clock only".into();
    surface.controls(&face).unwrap();
    assert_eq!(center(&mut surface, Edge::Up), Key::Play);
    center(&mut surface, Edge::Down);
    surface.bindings_changed();
    assert_eq!(center(&mut surface, Edge::Up), Key::None);
    center(&mut surface, Edge::Down);
    surface.pointer(Edge::Move, Point { x: 249, y: 233 });
    assert_eq!(center(&mut surface, Edge::Up), Key::None);
    center(&mut surface, Edge::Down);
    center(&mut surface, Edge::Lost);
    assert_eq!(center(&mut surface, Edge::Up), Key::None);
    center(&mut surface, Edge::Down);
    face.view = View::Scenes;
    surface.controls(&face).unwrap();
    face.view = View::Home;
    surface.controls(&face).unwrap();
    assert_eq!(center(&mut surface, Edge::Up), Key::None);
}

#[test]
fn turning_during_a_drag_preserves_motion_but_cancels_the_tap() {
    let mut surface = TouchSurface::default();
    surface.controls(&pairing()).unwrap();
    surface.smooth_scroll(false);
    center(&mut surface, Edge::Down);
    surface.turn(0);
    assert_eq!(center(&mut surface, Edge::Up), Key::Row3);

    center(&mut surface, Edge::Down);
    let first = surface.pointer(Edge::Move, Point { x: 233, y: 173 });
    assert!(first.rows < 0);
    assert!(surface.turn(-1).pixels > 0);
    let next = surface.pointer(Edge::Move, Point { x: 233, y: 113 });
    assert!(next.rows < 0);
    assert_eq!(center(&mut surface, Edge::Up), Key::None);

    surface.controls(&enabled()).unwrap();
    center(&mut surface, Edge::Down);
    assert_eq!(surface.turn(1).steps, 1);
    assert_eq!(center(&mut surface, Edge::Up), Key::Play);
}

#[test]
fn row_identity_and_local_controls_survive_redraws() {
    let mut face = pairing();
    let mut surface = TouchSurface::default();
    surface.controls(&face).unwrap();
    center(&mut surface, Edge::Down);
    face.choices.rows[2].id = "another".into();
    surface.controls(&face).unwrap();
    assert_eq!(center(&mut surface, Edge::Up), Key::None);
    let p = Point { x: 233, y: 233 };
    assert_eq!(surface.browser(p, p).key, Key::Row3);
    face.choices.rows[2].local_only = true;
    surface.controls(&face).unwrap();
    assert_eq!(surface.browser(p, p).key, Key::None);
    center(&mut surface, Edge::Down);
    face.choices.rows[2].note = "Current".into();
    surface.controls(&face).unwrap();
    assert_eq!(center(&mut surface, Edge::Up), Key::Row3);

    surface.record(Edge::Down, 233, 233);
    for i in 0..18 {
        surface.record(Edge::Move, 233 + i, 233);
    }
    surface.record(Edge::Up, 233, 233);
    while let Some(sample) = surface.take() {
        assert_eq!(surface.handle(sample).key, Key::None);
    }
    surface.record(Edge::Down, 233, 233);
    surface.invalidate();
    assert!(matches!(surface.take().unwrap().edge, Edge::Lost));
    assert!(!surface.waiting());
}

#[test]
fn overflow_cancels_the_previous_target_and_preserves_a_new_press() {
    let mut surface = TouchSurface::default();
    let face = pairing();
    surface.controls(&face).unwrap();
    for i in 0..16 {
        let edge = if i == 0 { Edge::Down } else { Edge::Move };
        surface.record(edge, 210 + i, 233);
    }
    surface.record(Edge::Down, 233, 233);
    surface.record(Edge::Up, 233, 233);
    for (edge, expected) in [
        (Edge::Lost, Key::None),
        (Edge::Down, Key::None),
        (Edge::Up, Key::Row3),
    ] {
        let sample = surface.take().unwrap();
        assert_eq!(sample.edge, edge);
        assert_eq!(surface.handle(sample).key, expected);
    }
    assert!(!surface.waiting());

    center(&mut surface, Edge::Down);
    surface.pointer(
        Edge::Move,
        Point {
            x: i32::MIN,
            y: 233,
        },
    );
    assert_eq!(center(&mut surface, Edge::Up), Key::None);
}
