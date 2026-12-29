use super::*;

#[test]
fn shared_inputs_and_explicit_ports() {
    let a = Entry {
        input: 1,
        port: 2,
        player: Player::Shield,
    };
    let b = Entry { port: 3, ..a };
    let r = Reading {
        input: 1,
        port: 3,
        awake: true,
        foreground: true,
        ..Default::default()
    };
    let view = resolve([a, b].into_iter(), r);
    assert_eq!(view.unique, None);
    assert_eq!(view.active, Player::Shield);
    assert!(view.cast && view.check_tv);
    let explicit = Reading {
        selected: Some(a),
        ..r
    };
    assert!(resolve([a, b].into_iter(), explicit).mismatch);
    assert!(
        !resolve(
            [a, b].into_iter(),
            Reading {
                selected: Some(Entry { port: 0, ..a }),
                ..r
            }
        )
        .check_tv
    );
    let c = Entry {
        player: Player::Roku,
        ..b
    };
    assert_eq!(resolve([a, c].into_iter(), r).active, Player::Off);
    let unique = resolve(
        [b].into_iter(),
        Reading {
            foreground: false,
            ..r
        },
    );
    assert_eq!(unique.unique, Some(0));
    assert_eq!(unique.commands, ARROWS);
    assert!(!unique.cast);
    assert_eq!(
        resolve(
            [b].into_iter(),
            Reading {
                changing: true,
                ..r
            }
        )
        .commands,
        0
    );
    assert_eq!(
        resolve([b].into_iter(), Reading { tv_off: true, ..r }).commands,
        0
    );
    assert!(!resolve([b].into_iter(), Reading { expired: true, ..r }).cast);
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
    let keys = [0x152, 0x252, 0x352];
    assert_eq!(shortcut(0x52, &keys, true), None);
    assert_eq!(shortcut(0x252, &keys, true), Some(1));
    assert_eq!(shortcut(0x152, &keys, false), None);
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
