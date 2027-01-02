use puck_dial::{
    menu::Tab,
    model::{Cursor, Key, ListWindow},
};
use puck_policy::{
    dial::{
        browser::{Gesture, Invalid, parse},
        pairing::{Effect, Event, Pairing, Stage},
        *,
    },
    level::{Input, Stop},
};
fn home() -> Context {
    Context {
        screen: Screen::default(),
        source: 10,
        limit: Some(-40),
    }
}

#[test]
fn a_turn_can_only_resume_against_the_same_context_before_its_deadline() {
    let mut c = Controls::default();
    c.turn(4);
    assert_eq!(c.level(home(), 70, true, false, false), Ok(None));
    let end = c.deadline();
    c.turn(-1);
    assert_eq!(c.level(home(), 95, true, false, false), Ok(None));
    assert_eq!(end, c.deadline());
    let mut copy = c;
    let result = copy.level(home(), end - 1, false, false, false);
    assert_eq!(result, Ok(Some(Input::Turn(3))));
    assert_eq!(copy.level(home(), end, false, false, false), Ok(None));
    assert_eq!(
        c.level(home(), end, false, false, false),
        Err(Stop::Expired)
    );
    let mut page = home();
    page.screen.page = Tab::Settings;
    for context in [
        Context {
            source: 11,
            ..home()
        },
        Context {
            limit: Some(-41),
            ..home()
        },
        Context {
            limit: None,
            ..home()
        },
        page,
    ] {
        c.turn(2);
        assert_eq!(c.level(home(), 1, true, false, false), Ok(None));
        assert_eq!(c.level(context, 2, false, false, false), Err(Stop::Source));
        assert_eq!(c.deadline(), 0);
    }
}

#[test]
fn a_busy_mute_tap_cannot_reverse_the_pending_change() {
    for queued_turn in [false, true] {
        let mut c = Controls::default();
        if queued_turn {
            c.turn(1);
            assert_eq!(c.level(home(), 10, true, false, false), Ok(None));
        }
        c.press(Key::Mute, home().screen, 0xfff, |_| true);
        assert_eq!(c.level(home(), 20, true, false, false), Err(Stop::Busy));
        assert_eq!(c.deadline(), 0);
        assert_eq!(c.level(home(), 30, false, false, false), Ok(None));

        c.press(Key::Mute, home().screen, 0xfff, |_| true);
        assert_eq!(
            c.level(home(), 40, false, false, false),
            Ok(Some(Input::ToggleMute))
        );
    }
}

#[test]
fn competing_intents_do_not_leak_into_the_next_control() {
    let mut c = Controls::default();
    let press = |c: &mut Controls, k| c.press(k, home().screen, 0xfff, |_| true);
    c.turn(1);
    press(&mut c, Key::Scene2);
    c.turn(-2);
    press(&mut c, Key::EquipmentRight);
    let s = c.take(home().screen, 0, 0);
    assert_eq!(s, Some(Choice::Scene(Key::Scene2)));
    assert_eq!(c.pending(), puck_policy::dial::Pending::Empty);
    press(&mut c, Key::Mute);
    assert_eq!(c.level(home(), 3, true, false, true), Err(Stop::Busy));
    assert_eq!(c.deadline(), 0);
    c.turn(-2);
    c.turn(2);
    assert_eq!(c.pending(), puck_policy::dial::Pending::Empty);
    c.turn(1);
    assert_eq!(c.level(home(), 5, true, false, false), Ok(None));
    press(&mut c, Key::FullRemote);
    assert_eq!(c.deadline(), 0);
}

#[test]
fn an_equipment_press_and_its_scope_are_consumed_together() {
    use puck_policy::routing::Scope;
    let home = home().screen;
    let favorites = Screen {
        page: Tab::Favorites,
        ..home
    };
    for (i, key) in [
        Key::EquipmentTop,
        Key::EquipmentRight,
        Key::EquipmentBottom,
        Key::EquipmentLeft,
    ]
    .into_iter()
    .enumerate()
    {
        let bit = 1 << i;
        for (screen, visible, overrides, expected) in [
            (home, 15, 15 ^ bit, Scope::Home),
            (home, bit, bit, Scope::Scene),
            (home, 15 ^ bit, bit, Scope::Hidden),
            (favorites, bit, bit, Scope::Favorite),
            (favorites, 15 ^ bit, bit, Scope::Hidden),
            (
                Screen {
                    page: Tab::Settings,
                    ..home
                },
                bit,
                0,
                Scope::Hidden,
            ),
            (
                Screen {
                    overlay: true,
                    ..home
                },
                bit,
                0,
                Scope::Hidden,
            ),
            (
                Screen {
                    confirming: true,
                    ..home
                },
                bit,
                0,
                Scope::Hidden,
            ),
        ] {
            let mut c = Controls::default();
            assert_eq!(c.press(key, home, 0, |_| false), Intent::Binding);
            let selected = c.take(screen, visible, overrides);
            if expected == Scope::Hidden {
                assert_eq!(selected, None);
            } else {
                assert_eq!(
                    selected,
                    Some(Choice::Equipment {
                        key,
                        scope: expected
                    })
                );
            }
            assert_eq!(c.take(home, 15, 15), None);
        }
    }
}

#[test]
fn final_player_check_uses_the_revised_page_and_route() {
    let home = home().screen;
    let up = Key::NavUp;
    let mask = up.player_bit();
    let verify = Controls::verify_player;
    assert_eq!(verify(up, home, mask), Intent::Player);
    assert_eq!(verify(up, home, 0), Intent::None);
    assert_eq!(verify(Key::Scene1, home, mask), Intent::None);
    assert_eq!(
        verify(
            up,
            Screen {
                page: Tab::Keypad,
                ..home
            },
            mask
        ),
        Intent::Player
    );
    assert_eq!(
        verify(
            up,
            Screen {
                page: Tab::Settings,
                ..home
            },
            mask
        ),
        Intent::None
    );
    for screen in [
        Screen {
            overlay: true,
            ..home
        },
        Screen {
            confirming: true,
            ..home
        },
    ] {
        assert_eq!(
            verify(Key::Play, screen, Key::Play.player_bit()),
            Intent::None
        );
    }
}

#[test]
fn assigned_panels_and_deferred_inputs_are_distinct() {
    use puck_policy::dial::Pending;
    let mut c = Controls::default();
    c.turn(2);
    assert_eq!(c.pending(), Pending::Level);
    assert_eq!(
        c.press(Key::Scene1, home().screen, 0, |_| false),
        Intent::HomeScene
    );
    assert_eq!(c.pending(), Pending::Choice);
    assert_eq!(
        c.take(home().screen, 0, 0),
        Some(Choice::Scene(Key::Scene1))
    );
    assert_eq!(c.pending(), Pending::Empty);
    for (i, key) in [
        Key::ReceiverHandset,
        Key::TvHandset,
        Key::DiscHandset,
        Key::ShieldHandset,
    ]
    .into_iter()
    .enumerate()
    {
        c.turn(1);
        assert_eq!(
            c.press(key, home().screen, 0, |slot| slot != i),
            Intent::None
        );
        assert_eq!(c.pending(), Pending::Empty);
        assert_eq!(
            c.press(key, home().screen, 0, |slot| slot == i),
            Intent::Panel
        );
        assert_eq!(
            c.press(Key::FullRemote, home().screen, 0, |slot| slot == i),
            Intent::Panel
        );
    }
    assert_eq!(
        c.press(Key::FullRemote, home().screen, 0, |_| false),
        Intent::None
    );
}

#[test]
fn result_changes_and_cancel_cannot_connect_a_previous_row() {
    let mut p = Pairing::default();
    p.update(Event::Open);
    assert_eq!(p.update(Event::Select(0)), Effect::Find);
    p.update(Event::Matches(2));
    p.update(Event::Select(1));
    assert_eq!(p.stage, Stage::Review);
    p.update(Event::Matches(0));
    assert_eq!(p.stage, Stage::Results);
    assert_eq!(p.update(Event::Select(1)), Effect::None);
    assert_eq!(p.update(Event::Back), Effect::Cancel);
    p.update(Event::Matches(4));
    assert_eq!(p.stage, Stage::Devices);
    assert_eq!(p.update(Event::Select(2)), Effect::Form);
    assert_eq!(p.update(Event::Select(1)), Effect::Find);
    p.update(Event::Matches(3));
    p.update(Event::Select(2));
    assert_eq!(p.update(Event::Select(1)), Effect::Connect);
    assert_eq!(p.selected, 2);
    assert_eq!(p.update(Event::Select(1)), Effect::None);
    p.update(Event::Close);
    p.update(Event::Saved);
    assert_eq!(p.stage, Stage::Closed);
}

#[test]
fn device_forms_move_with_the_discovery_results_and_never_connect() {
    for count in [0, 1, 3, 65535] {
        let mut p = Pairing::default();
        assert_eq!(p.handle(Event::Open), (Effect::None, true));
        assert_eq!(p.handle(Event::Select(3)), (Effect::Form, false));
        assert_eq!(p.handle(Event::Select(4)), (Effect::None, false));
        assert_eq!(p.handle(Event::Select(1)), (Effect::Find, true));
        assert_eq!(p.handle(Event::Matches(count)), (Effect::None, true));
        assert_eq!(p.handle(Event::Matches(count)), (Effect::None, true));
        assert_eq!(p.handle(Event::Select(count)), (Effect::Form, false));
        assert_eq!(p.handle(Event::Select(count + 1)), (Effect::None, false));
        assert_eq!(p.stage, Stage::Results);
        if count > 0 {
            p.update(Event::Select(count - 1));
            assert_eq!(p.selected, count - 1);
            assert_eq!(p.handle(Event::Select(0)), (Effect::None, false));
            assert_eq!(p.handle(Event::Select(1)), (Effect::Connect, true));
            assert_eq!(p.handle(Event::Failed), (Effect::None, true));
            assert_eq!(p.handle(Event::Select(0)), (Effect::None, false));
            assert_eq!(p.handle(Event::Select(1)), (Effect::Form, false));
        }
    }
}

#[test]
fn permission_bits_match_the_transport_order_and_never_enable_a_neighbor() {
    let keys = [
        Key::NavUp,
        Key::NavDown,
        Key::NavLeft,
        Key::NavRight,
        Key::Select,
        Key::NavBack,
        Key::NavHome,
        Key::Play,
        Key::PlayOnly,
        Key::PauseOnly,
        Key::Previous,
        Key::Next,
    ];
    for (i, key) in keys.into_iter().enumerate() {
        assert_eq!(key.player_bit(), 1 << i);
        let mut c = Controls::default();
        assert_eq!(
            c.press(key, Screen::default(), 1 << i, |_| false),
            Intent::Player
        );
        assert_eq!(
            c.press(key, Screen::default(), 0xfff ^ (1 << i), |_| false),
            Intent::None
        );
    }
    let mut rows = Cursor {
        window: ListWindow {
            count: 6,
            first: 0,
            offset: 30,
        },
        index: Some(4),
        current: Some(1),
        selectable: 16,
    };
    let mut hit = |usage| rows.keyboard(Tab::Pairing, usage, false, false, Key::CloseMenu);
    assert_eq!(hit(0x28), Key::Row5);
    assert_eq!(hit(0x29), Key::CloseMenu);
    assert_eq!(hit(0x51), Key::None);
    assert_eq!((rows.index, rows.window.position()), (Some(5), 120));
}

#[test]
fn browser_and_replay_use_the_same_bounded_gesture_syntax() {
    assert_eq!(
        parse("touch 0 1 465 200"),
        Ok(Gesture::Tap([0, 1, 465, 200]))
    );
    assert_eq!(parse("turn -6"), Ok(Gesture::Turn(-6)));
    assert_eq!(parse("touch -1 4 5 6"), Err(Invalid::Outside));
    assert_eq!(parse("touch 466 4 5 6"), Err(Invalid::Outside));
    for text in [
        "touch 1 2 3 4 5",
        "turn 0",
        "turn 7",
        "turn -1x",
        "turn 4 ",
        "turn 9999999999999999999999",
    ] {
        assert_eq!(parse(text), Err(Invalid::Syntax));
    }
}

#[test]
fn compression_rows_never_survive_a_source_or_option_change() {
    use equipment::{Compression, Event::*};
    let mut c = Compression::default();
    assert_eq!(c.update(Open, true, 0b11101, Some(4)).current, Some(3));
    assert_eq!(c.update(Pick(1), true, 0b11111, Some(4)).chosen, None);
    c.update(Open, true, 0b11101, Some(4));
    assert_eq!(c.update(Pick(2), false, 0b11101, Some(4)).chosen, None);
    c.update(Open, true, 0b11101, Some(4));
    assert_eq!(c.update(Pick(1), true, 0b11101, Some(4)).chosen, Some(2));
    assert_eq!(c.update(Pick(1), true, 0b11101, Some(4)).chosen, None);
}

#[test]
fn browser_only_submits_one_bounded_action() {
    use browser::{Action, REQUEST_LIMIT, Reject, Submission, submit};
    use puck_policy::{
        bindings::Device,
        shortcuts::{Modifiers, Trigger},
    };
    let valid = |fields: &str, action| {
        let body = format!(r#"{{"version":"4294967295",{fields}}}"#);
        assert_eq!(
            submit(body.as_bytes()),
            Ok(Submission {
                version: u32::MAX,
                action
            }),
            "{body}"
        );
    };
    valid(r#""gesture":"turn -2""#, Action::Gesture(Gesture::Turn(-2)));
    valid(r#""page":"shortcuts""#, Action::Page(Tab::Shortcuts));
    valid(r#""guide":false"#, Action::Guide(false));
    valid(r#""follow":true"#, Action::Follow(true));
    valid(r#""usage":88"#, Action::Usage(88));
    valid(r#""playback":"toggle""#, Action::Playback(Key::Play));
    valid(r#""playback":"next""#, Action::Playback(Key::Next));
    valid(
        r#""usage":4,"shift":true,"modifier":"ctrl""#,
        Action::Shortcut(Trigger::new(4, Modifiers::CtrlShift).unwrap()),
    );
    valid(
        r#""usage":101,"modifier":"alt","shift":false"#,
        Action::Shortcut(Trigger::new(101, Modifiers::Alt).unwrap()),
    );
    valid(
        r#""remote":"tv","key":"settings""#,
        Action::TvKey("settings"),
    );
    valid(
        r#""remote":"shield","key":"toggle""#,
        Action::ShieldKey("toggle"),
    );
    for role in Device::ALL {
        valid(
            &format!(
                r#""handset":"{}","x":123.125,"y":65535,"revision":"0""#,
                role.role()
            ),
            Action::Handset {
                role,
                x: 123.125,
                y: 65535.,
                revision: 0,
            },
        );
    }
    for fields in [
        r#""page":"step""#,
        r#""playback":"home""#,
        r#""playback":"power""#,
        r#""playback":"next","remote":"shield""#,
        r#""page":"choices""#,
        r#""page":"home","page":"settings""#,
        r#""page":"home","delivery":"sent""#,
        r#""page":"home","guide":true"#,
        r#""guide":0"#,
        r#""usage":4"#,
        r#""usage":40.9"#,
        r#""usage":296"#,
        r#""usage":40,"shift":false"#,
        r#""usage":3,"modifier":"alt","shift":true"#,
        r#""usage":101,"modifier":"win","shift":false"#,
        r#""remote":"disc","key":"back""#,
        r#""remote":"shield","key":"power""#,
        r#""handset":"disc","x":0,"y":1e600,"revision":"1""#,
        r#""handset":"receiver","x":-0.1,"y":2,"revision":"1""#,
        r#""handset":"tv","x":true,"y":2,"revision":"1""#,
        r#""gesture":"turn 1","readings":{}"#,
        r#""follow":{"on":true}"#,
        r#""gesture":"turn 0""#,
        r#""page":"home"/*ignored*/"#,
    ] {
        let body = format!(r#"{{"version":"0",{fields}}}"#);
        assert_eq!(submit(body.as_bytes()), Err(Reject::Invalid), "{body}");
    }
    for v in ["00", "+1", "-1", "", "4294967296", " 3"] {
        let body = format!(r#"{{"version":"{v}","page":"home"}}"#);
        assert_eq!(submit(body.as_bytes()), Err(Reject::Stale));
    }
    assert_eq!(
        submit(br#"{"version":"0","gesture":"touch 1 2 3 466"}"#),
        Err(Reject::Outside)
    );
    assert_eq!(
        submit(br#"{"version":"4","handset":"tv","x":0,"y":1}"#),
        Err(Reject::Reopen)
    );
    assert_eq!(
        submit(br#"{"version":"4","handset":"tv","revision":"02","x":0,"y":1}"#),
        Err(Reject::Reopen)
    );
    let mut at_limit = br#"{"version":"0","page":"home"}"#.to_vec();
    at_limit.resize(REQUEST_LIMIT, b' ');
    assert!(submit(&at_limit).is_ok());
    at_limit.push(b' ');
    assert_eq!(submit(&at_limit), Err(Reject::Invalid));
}

#[test]
fn keyboard_selection_starts_at_the_window_and_preserves_fractional_scroll() {
    let mut cursor = Cursor {
        window: ListWindow::new(12),
        selectable: 31,
        ..Default::default()
    };
    let key = |c: &mut Cursor, usage| c.keyboard(Tab::Choices, usage, false, false, Key::Back);
    cursor.window.set(150);
    assert_eq!(key(&mut cursor, 0x28), Key::None);
    key(&mut cursor, 0x51);
    assert_eq!((cursor.index, cursor.window.position()), (Some(2), 120));
    assert_eq!(key(&mut cursor, 0x28), Key::Row1);
    cursor.index = None;
    cursor.current = Some(3);
    cursor.window.set(150);
    key(&mut cursor, 0x51);
    assert_eq!((cursor.index, cursor.window.position()), (Some(4), 150));
    assert_eq!(key(&mut cursor, 0x58), Key::Row3);
    cursor.window.set_first(5);
    assert_eq!(key(&mut cursor, 0x28), Key::None);
    cursor.window.set_first(usize::MAX);
    cursor.index = Some(usize::MAX);
    assert_eq!(key(&mut cursor, 0x28), Key::None);
    key(&mut cursor, 0x51);
    assert_eq!(cursor.index, Some(11));
    cursor.window = ListWindow::default();
    assert_eq!(key(&mut cursor, 0x28), Key::None);
}
