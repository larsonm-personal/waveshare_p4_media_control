use super::*;

use puck_dial::model::Scene;

#[test]
fn shared_inputs_and_explicit_ports() {
    let a = Entry {
        input: "BD",
        port: "HDMI 1",
        player: Scene::Shield,
    };
    let b = Entry {
        port: "HDMI 2",
        ..a
    };
    let r = Reading {
        input: "BD",
        port: "HDMI 2",
        awake: true,
        foreground: true,
        ..Default::default()
    };
    let shared = Routes::new([a, b]);
    let view = shared.resolve(r);
    assert_eq!(view.unique, None);
    assert_eq!(view.active, Scene::Shield);
    assert!(view.cast && view.check_tv);
    assert!(
        shared
            .resolve(Reading {
                selected: Some(a),
                ..r
            })
            .mismatch
    );
    let no_port = Entry { port: "", ..a };
    assert!(
        !shared
            .resolve(Reading {
                selected: Some(no_port),
                ..r
            })
            .check_tv
    );
    let c = Entry {
        player: Scene::Roku,
        ..b
    };
    assert_eq!(Routes::new([a, c]).resolve(r).active, Scene::Off);
    let single = Routes::new([b]);
    let unique = single.resolve(Reading {
        foreground: false,
        ..r
    });
    assert_eq!(unique.unique, Some(0));
    assert_eq!(unique.commands, ARROWS);
    assert!(!unique.cast);
    assert_eq!(
        single
            .resolve(Reading {
                changing: true,
                ..r
            })
            .commands,
        0
    );
    assert_eq!(single.resolve(Reading { tv_off: true, ..r }).commands, 0);
    assert!(!single.resolve(Reading { expired: true, ..r }).cast);
}

#[test]
fn empty_and_repeated_inputs_preserve_indices_and_rotation_order() {
    let off = Entry::default();
    let tv = Entry {
        port: "HDMI 1",
        ..off
    };
    let disc = Entry {
        input: "BD",
        player: Scene::Disc,
        ..off
    };
    let roku = Entry {
        input: "DVD",
        player: Scene::Roku,
        ..off
    };
    let routes = Routes::new([off, disc, roku, disc, tv]);
    assert_eq!(routes.unique("BD"), None);
    assert_eq!(routes.unique("DVD"), Some(2));
    assert_eq!(routes.unique(""), None);
    assert_eq!(routes.next("missing"), "BD");
    assert_eq!(routes.next("BD"), "DVD");
    assert_eq!(routes.next("DVD"), "BD");
    let mut reading = Reading {
        input: "DVD",
        selected: Some(tv),
        ..Default::default()
    };
    assert!(routes.resolve(reading).mismatch);
    reading.port = "HDMI 1";
    assert_eq!(routes.resolve(reading).active, Scene::Roku);
}

#[test]
fn handsets_use_only_explicitly_allowed_transports() {
    let b = Button {
        api: true,
        permits_ir: true,
        assigned: true,
        ..Default::default()
    };
    assert_eq!(handset(Mode::IpFirst, b), Delivery::Api);
    assert_eq!(
        handset(Mode::IpFirst, Button { api: false, ..b }),
        Delivery::Infrared
    );
    assert_eq!(
        handset(Mode::IpOnly, Button { api: false, ..b }),
        Delivery::NoApi
    );
    assert_eq!(
        handset(
            Mode::IrOnly,
            Button {
                permits_ir: false,
                ..b
            }
        ),
        Delivery::RequiresApi
    );
    assert_eq!(
        handset(
            Mode::IrOnly,
            Button {
                assigned: false,
                ..b
            }
        ),
        Delivery::Missing
    );
    assert_eq!(
        handset(
            Mode::IpFirst,
            Button {
                explicit_ir: true,
                ..b
            }
        ),
        Delivery::Infrared
    );
    assert_eq!(
        handset(
            Mode::IpOnly,
            Button {
                api: false,
                waiting_for_app: true,
                ..b
            }
        ),
        Delivery::NoApp
    );
    for mode in [Mode::IpOnly, Mode::IpFirst, Mode::IrOnly] {
        assert_eq!(handset(mode, Button { busy: true, ..b }), Delivery::Busy);
        assert_eq!(
            handset(
                mode,
                Button {
                    disabled: true,
                    ..b
                }
            ),
            Delivery::Disabled
        );
    }
}

#[test]
fn keyboard_and_home_lookup_are_exact() {
    use crate::shortcuts::{Modifiers, Shortcut, Trigger};
    let key = |modifiers| Trigger::new(0x52, modifiers).unwrap();
    let keys = [
        Shortcut {
            trigger: key(Modifiers::Ctrl),
            bind: 0,
        },
        Shortcut {
            trigger: key(Modifiers::AltShift),
            bind: 1,
        },
        Shortcut {
            trigger: key(Modifiers::CtrlShift),
            bind: 2,
        },
    ];
    assert_eq!(shortcut(key(Modifiers::Alt), &keys, true), None);
    assert_eq!(shortcut(key(Modifiers::AltShift), &keys, true), Some(&1));
    assert_eq!(shortcut(key(Modifiers::Ctrl), &keys, false), None);
    assert_eq!(binding(1, 15, false, 3), Scope::Scene);
    assert_eq!(binding(3, 15, false, 3), Scope::Home);
    assert_eq!(binding(1, 15, true, 3), Scope::Favorite);
    assert_eq!(binding(1, 13, false, 3), Scope::Hidden);
    assert!(!player_key(1, ALL, false));
    assert!(player_key(128, PLAYBACK, false));
    assert!(!player_key(3, ALL, true));
    assert!(!player_key(4, 3, true));
}

fn request() -> Press {
    Press {
        now: 100,
        operation: 0,
        pins: Pins {
            config: 1,
            receiver: 2,
            tv: 3,
            shield: 4,
            assistant: 5,
            owner: 6,
        },
        lane: Lane::Player,
        event: Event::Request,
    }
}

#[test]
fn changed_authority_or_route_never_sends() {
    let p = request();
    let a = p.pins;
    for pins in [
        Pins { config: 2, ..a },
        Pins { receiver: 3, ..a },
        Pins { tv: 4, ..a },
        Pins { shield: 5, ..a },
        Pins { assistant: 6, ..a },
        Pins { owner: 7, ..a },
    ] {
        let mut queue = Presses::default();
        let permit = queue.apply(p);
        assert_eq!(permit.deadline, 2100);
        let job = Press {
            operation: permit.operation,
            event: Event::Dispatch,
            ..p
        };
        assert_eq!(queue.apply(Press { pins, ..job }).result, Result::Blocked);
        assert_eq!(queue.apply(job).result, Result::Ignored);
        let op = queue.apply(p).operation;
        assert_eq!(
            queue
                .apply(Press {
                    now: 2100,
                    operation: op,
                    ..job
                })
                .result,
            Result::Blocked
        );
    }
}

#[test]
fn only_the_confirmed_tv_change_can_advance_a_handset_receipt() {
    let p = Press {
        lane: Lane::Handset,
        ..request()
    };
    let switched = Pins { tv: 4, ..p.pins };
    let confirmed = Event::TvInputConfirmed(4);
    for (event, pins, expected) in [
        (confirmed, switched, Result::Sent),
        (Event::Sent, switched, Result::Uncertain),
        (
            confirmed,
            Pins {
                owner: 7,
                ..switched
            },
            Result::Uncertain,
        ),
        (
            confirmed,
            Pins {
                config: 2,
                ..switched
            },
            Result::Uncertain,
        ),
        (confirmed, Pins { tv: 5, ..switched }, Result::Uncertain),
        (
            Event::TvInputConfirmed(5),
            Pins { tv: 5, ..switched },
            Result::Uncertain,
        ),
    ] {
        let mut queue = Presses::default();
        let job = Press {
            operation: queue.apply(p).operation,
            event: Event::Dispatch,
            ..p
        };
        assert_eq!(queue.apply(job).result, Result::Allowed);
        let receipt = Press { event, pins, ..job };
        assert_eq!(queue.apply(receipt).result, expected);
        assert_eq!(queue.apply(receipt).result, Result::Ignored);
    }
}

#[test]
fn one_shot_preserves_the_receipt_and_never_replays() {
    let mut queue = Presses::default();
    let p = request();
    let first = queue.apply(p);
    assert_eq!(queue.apply(p).result, Result::Busy);
    let job = Press {
        operation: first.operation,
        event: Event::Dispatch,
        ..p
    };
    assert_eq!(queue.apply(job).result, Result::Allowed);
    assert_eq!(queue.apply(job).result, Result::Ignored);
    assert_eq!(
        queue
            .apply(Press {
                event: Event::Uncertain,
                ..job
            })
            .result,
        Result::Uncertain
    );
    assert_eq!(queue.apply(job).result, Result::Ignored);
    let second = queue.apply(p);
    assert_ne!(second.operation, first.operation);
    assert_eq!(
        queue
            .apply(Press {
                event: Event::Sent,
                ..job
            })
            .result,
        Result::Ignored
    );
    assert_eq!(
        queue
            .apply(Press {
                operation: second.operation,
                ..job
            })
            .result,
        Result::Allowed
    );
    assert_eq!(
        queue
            .apply(Press {
                event: Event::Sent,
                operation: second.operation,
                pins: Pins {
                    owner: 99,
                    ..p.pins
                },
                ..job
            })
            .result,
        Result::Uncertain
    );
}
