use puck_policy::{
    direct::Direct,
    level::{
        self, Input, Level, Reading,
        session::{Event, Session},
    },
    room::dispatch::{Context, Evidence, Grant, Pending, SceneOrder, Sources, Work::*, Worker},
    routing::Lane,
    scene::Device,
};

#[test]
fn a_player_and_a_handset_borrow_different_evidence() {
    let ctx = Context {
        now: 200,
        ..Default::default()
    };
    let direct = ShieldKey.prepare(ctx, 0, true).unwrap();
    assert_eq!(
        (direct.worker, direct.grant, direct.lane),
        (Worker::Shield, Grant::Press, Lane::Handset)
    );
    assert_eq!(direct.evidence(), Evidence::Shield);
    assert_eq!(
        direct.sources,
        Sources {
            shield: true,
            ..Default::default()
        }
    );
    assert_eq!(direct.deadline, 2200);
    assert_eq!(TvKey.prepare(ctx, 0, false).unwrap().lane, Lane::Remote);
    assert!(TvInput.prepare(ctx, 0, false).is_none());
    assert!(TvInput.prepare(ctx, 0, true).unwrap().sources.tv);
    let shared = ShieldPlayer.prepare(ctx, 0, false).unwrap();
    assert_eq!(shared.lane, Lane::Player);
    assert_eq!(shared.evidence(), Evidence::RouteShield);
    assert_eq!(
        shared.sources,
        Sources {
            receiver: true,
            tv: true,
            shield: true,
            assistant: false
        }
    );
    let ir = Infrared.prepare(ctx, 0, true).unwrap();
    assert_eq!(
        ir.sources,
        Sources {
            assistant: true,
            ..Default::default()
        }
    );
    assert_eq!(ir.evidence(), Evidence::None);
    for key in [DiscPlayer, RokuPlayer] {
        let plan = key.prepare(ctx, 0, false).unwrap();
        assert_eq!(plan.worker, Worker::Assistant);
        assert_eq!(plan.evidence(), Evidence::Route);
        assert_eq!(
            plan.sources,
            Sources {
                receiver: true,
                tv: true,
                shield: false,
                assistant: true
            }
        );
        assert!(key.prepare(ctx, 0, true).is_none());
    }
    for setter in [
        TvPower,
        ReceiverPower,
        Audio,
        Outlet,
        Check,
        Light,
        Volume,
        Mute,
        Read,
        Compression,
    ] {
        assert!(setter.prepare(ctx, 0, true).is_none());
        assert!(setter.prepare(ctx, 0, false).is_none());
    }
}

#[test]
fn a_scene_needs_the_current_run_and_exact_kind_of_dispatch() {
    for (command, device) in [
        (ReceiverPower, Device::Receiver),
        (TvPower, Device::Tv),
        (ReceiverInput, Device::Input),
        (Audio, Device::Audio),
        (Outlet, Device::Outlet),
    ] {
        let ctx = Context {
            now: 14,
            scene: Some(SceneOrder {
                run: 3,
                ticket: 19,
                device,
            }),
            ..Default::default()
        };
        let granted = command.prepare(ctx, 3, false).unwrap();
        assert_eq!(granted.grant, Grant::Scene { run: 3, ticket: 19 });
        assert!(
            command
                .prepare(
                    Context {
                        now: u64::MAX,
                        ..ctx
                    },
                    3,
                    false
                )
                .is_none()
        );
        assert_eq!(granted.sources, Sources::default());
        assert!(command.prepare(ctx, 3, true).is_none());
        assert!(command.prepare(ctx, 2, false).is_none());
        for other in [
            ReceiverPower,
            TvPower,
            ReceiverInput,
            Audio,
            Outlet,
            Light,
            Check,
            TvInput,
            Compression,
            Mute,
            Infrared,
        ] {
            assert_eq!(other.prepare(ctx, 3, false).is_some(), other == command);
        }
    }
}

#[test]
fn one_absolute_control_cannot_borrow_another_ticket() {
    for command in [Check, Outlet, Compression] {
        let mut ctx = Context {
            now: 500,
            light: Pending {
                operation: 9,
                deadline: 520,
            },
            direct: Some((
                command,
                Pending {
                    operation: 10,
                    deadline: 540,
                },
            )),
            ..Default::default()
        };
        let control = command.prepare(ctx, 0, false).unwrap();
        assert_eq!((control.grant, control.deadline), (Grant::Direct(10), 540));
        assert_eq!(control.sources.assistant, command != Compression);
        assert_eq!(control.sources.receiver, command == Compression);
        assert_eq!(
            control.evidence() == Evidence::Receiver,
            command == Compression
        );
        let light = Light.prepare(ctx, 0, false).unwrap();
        assert_eq!((light.grant, light.deadline), (Grant::Light(9), 520));
        for other in [Outlet, Check, Compression, Volume, Mute] {
            assert_eq!(other.prepare(ctx, 0, false).is_some(), other == command);
        }
        ctx.now = 520;
        assert!(Light.prepare(ctx, 0, false).is_none());
        assert!(command.prepare(ctx, 0, false).is_some());
        ctx.now = 540;
        assert!(command.prepare(ctx, 0, false).is_none());
    }
}

#[test]
fn level_readback_cannot_repeat_a_write() {
    let mut session = Session::default();
    let buttons = Direct::default();
    let shown = Reading {
        level: Level {
            half_db: -80,
            muted: false,
        },
        source: 4,
        started: 100,
    };
    let write = session
        .step(
            110,
            Event::Gesture(Input::Turn(-1)),
            Some(shown),
            Some(-60),
            true,
        )
        .unwrap()
        .unwrap();
    let ctx = Context::current(111, &session, &buttons, None);
    let plan = Volume.prepare(ctx, 0, true).unwrap();
    assert_eq!(plan.grant, Grant::Level(write.ticket));
    assert_eq!(plan.deadline, write.ticket.deadline);
    assert!(Mute.prepare(ctx, 0, true).is_none());
    assert!(Read.prepare(ctx, 0, true).is_none());
    let pending = session
        .step(
            130,
            Event::Delivered {
                id: write.ticket.operation,
                status: level::Delivery::Sent,
                receipt: 115,
            },
            Some(Reading {
                started: 120,
                ..shown
            }),
            Some(-60),
            true,
        )
        .unwrap()
        .unwrap();
    let ctx = Context::current(131, &session, &buttons, None);
    let confirm = Read.prepare(ctx, 0, false).unwrap();
    assert_eq!(confirm.grant, Grant::Level(pending.ticket));
    assert_ne!(pending.ticket.operation, write.ticket.operation);
    assert_eq!(confirm.deadline, plan.deadline);
    assert!(Volume.prepare(ctx, 0, false).is_none());
    assert!(
        Read.prepare(
            Context {
                now: plan.deadline,
                ..ctx
            },
            0,
            false
        )
        .is_none()
    );
}
#[test]
fn zero_ids_never_reserve_settings_even_with_a_future_deadline() {
    let pending = Pending {
        operation: 0,
        deadline: 100,
    };
    let ctx = Context {
        now: 1,
        direct: Some((Outlet, pending)),
        light: pending,
        level: Some((
            Volume,
            level::session::Ticket {
                operation: 0,
                source: 1,
                deadline: 100,
            },
        )),
        ..Default::default()
    };
    for command in [Outlet, Light, Volume] {
        assert!(command.prepare(ctx, 0, false).is_none());
    }
}
