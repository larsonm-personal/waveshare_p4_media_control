use super::*;
use crate::{assistant::Observation, scene::Power};

#[test]
fn a_route_change_expires_only_an_affected_preflight_and_never_reopens_cast() {
    use crate::{
        monitor::{Diagnostics, Event as Monitor},
        routing::{Event, Lane, Pins, Press, Presses, Result as Receipt},
    };
    let mut room = Room::default();
    for (shield, source, lane, allowed) in [
        (4, false, Lane::Player, false),
        (0, false, Lane::Player, true),
        (4, true, Lane::Player, false),
        (0, true, Lane::Player, false),
        (4, true, Lane::Handset, true),
        (4, true, Lane::Remote, true),
    ] {
        let mut presses = Presses::default();
        let mut monitor = Diagnostics::default();
        let pins = Pins {
            config: 1,
            receiver: 2,
            tv: 3,
            shield: 4,
            ..Default::default()
        };
        assert!(monitor.advance(100, Monitor::Watch(pins)).watching);
        let request = Press {
            now: 101,
            operation: 0,
            lane,
            pins: Pins { shield, ..pins },
            event: Event::Request,
        };
        let reservation = presses.apply(request);
        assert_eq!(reservation.result, Receipt::Reserved);
        // Cast clock motion alone cannot interrupt a gesture.
        room.observed(
            Changes {
                values: true,
                clock_only: true,
                ..Default::default()
            },
            &mut presses,
            &mut monitor,
        );
        assert!(
            monitor
                .advance(
                    102,
                    Monitor::Update {
                        route: pins,
                        sampled: 102
                    }
                )
                .watching
        );
        // Simulate an A-B-A source sequence whose hardware pins are unchanged.
        for _ in 0..2 {
            room.observed(
                Changes {
                    values: true,
                    source,
                    shield: !source,
                    ..Default::default()
                },
                &mut presses,
                &mut monitor,
            );
        }
        assert!(
            !monitor
                .advance(
                    103,
                    Monitor::Update {
                        route: pins,
                        sampled: 103
                    }
                )
                .watching
        );
        let send = Press {
            now: 104,
            operation: reservation.operation,
            event: Event::Dispatch,
            ..request
        };
        assert_eq!(
            presses.apply(send).result,
            if allowed {
                Receipt::Allowed
            } else {
                Receipt::Blocked
            }
        );
        if allowed {
            room.observed(
                Changes {
                    values: true,
                    source: true,
                    ..Default::default()
                },
                &mut presses,
                &mut monitor,
            );
            assert_eq!(
                presses
                    .apply(Press {
                        event: Event::Sent,
                        ..send
                    })
                    .result,
                Receipt::Sent
            );
        }
        assert_eq!(presses.apply(send).result, Receipt::Ignored);
    }
}

fn present(room: &mut Room, mut frame: Frame) -> View {
    frame.picture += 1;
    room.commit(1, frame, Scene::default(), false);
    room.view()
}

#[test]
fn no_change_clock_motion_and_control_replacement_have_different_identities() {
    let mut room = Room::default();
    room.boot(801);
    let first = present(&mut room, Frame::default());
    assert_eq!(
        first,
        View {
            serial: 1,
            controls: 801,
            picture: 1
        }
    );
    let mut presses = Default::default();
    let mut diagnostics = Default::default();
    let clocks = Changes {
        values: true,
        clock_only: true,
        ..Default::default()
    };
    room.observed(clocks, &mut presses, &mut diagnostics);
    assert_eq!(present(&mut room, Frame::default()), first);
    let clock = present(
        &mut room,
        Frame {
            picture: 1,
            ..Frame::default()
        },
    );
    assert_eq!(
        clock,
        View {
            picture: 2,
            serial: 2,
            ..first
        }
    );
    room.observed(
        Changes {
            keys: true,
            ..clocks
        },
        &mut presses,
        &mut diagnostics,
    );
    let enabled = present(
        &mut room,
        Frame {
            picture: 1,
            ..Frame::default()
        },
    );
    assert_eq!(
        enabled,
        View {
            serial: 3,
            controls: 802,
            ..clock
        }
    );
    let moved = present(
        &mut room,
        Frame {
            picture: 1,
            moved: true,
            ..Frame::default()
        },
    );
    assert_eq!(
        moved,
        View {
            serial: 4,
            controls: 803,
            ..clock
        }
    );
    let changed = present(
        &mut room,
        Frame {
            picture: 1,
            assets_changed: true,
            ..Frame::default()
        },
    );
    assert_eq!(
        changed,
        View {
            serial: 5,
            controls: 804,
            ..clock
        }
    );
    room.authorized();
    assert_eq!(
        room.view(),
        View {
            serial: 6,
            controls: 805,
            ..clock
        }
    );
    room.publish();
    assert_eq!(
        room.view(),
        View {
            serial: 7,
            controls: 805,
            ..clock
        }
    );
}

#[test]
fn local_input_wins_and_browser_receipt_never_paints() {
    let mut r = Room::default();
    r.boot(u32::MAX);
    let start = present(&mut r, Frame::default());
    let tab = Input {
        submitted: Some(start.controls),
        other_browser: true,
        ..Input::default()
    };
    let idle = Operations::default();
    assert_eq!(r.begin(Input { local: true, ..tab }, idle), Receipt::Local);
    assert_eq!(
        r.begin(
            Input {
                turned: true,
                ..tab
            },
            idle
        ),
        Receipt::Local
    );
    assert_eq!(r.view(), start);
    assert_eq!(r.begin(tab, idle), Receipt::Replace);
    assert!(!r.finish(false, idle).0);
    let received = present(&mut r, Frame::default());
    assert_eq!(
        received,
        View {
            controls: 0,
            serial: 2,
            picture: 1
        }
    );
    assert_eq!(r.begin(tab, idle), Receipt::Stale);
    assert_eq!(r.view(), received);

    let finger = Input {
        local: true,
        ..Input::default()
    };
    let before = Operations {
        light: 101,
        level: 93,
        direct: 12,
    };
    let next = Operations {
        light: 102,
        level: 93,
        direct: 0,
    };
    assert_eq!(r.begin(finger, before), Receipt::Accepted);
    assert_eq!(
        r.finish(true, next),
        (true, Operations { level: 0, ..before })
    );
    let down = present(&mut r, Frame::default());
    for _ in 0..5 {
        r.begin(finger, next);
        assert_eq!(r.finish(true, next), (false, idle));
        assert_eq!(present(&mut r, Frame::default()), down);
    }
    r.begin(finger, next);
    assert!(r.finish(false, next).0);
    assert_eq!(r.view().controls, down.controls + 1);
    // One complete local gesture between ticks.
    r.begin(finger, next);
    assert!(r.finish(false, next).0);
    assert_eq!(r.view().controls, down.controls + 2);
}

#[test]
fn the_oldest_evidence_drives_the_next_refresh() {
    let mut r = Room::default();
    let snapshot = Observation {
        source: 2,
        started: 10,
        received: 100,
        slot: 0,
        power: Power::On,
    };
    let mut times = Samples {
        watch: true,
        receiver: 5005,
        shield: 5006,
        assistant: 5004,
        signal: 5010,
        source: 2,
        ..Default::default()
    };
    let next = Deadlines::default();
    let quality = r.observe(5007, times, [Some(snapshot)]).unwrap();
    assert!(quality.receiver && quality.shield && quality.assistant && !quality.signal);
    assert!(!quality.tv && !quality.cast);
    assert_eq!(quality.unavailable, [0; 4]);
    assert_eq!(r.schedule(5007, next, false).delay, 3);
    // Invalid tails, a duplicate or an out-of-order slot must not
    // replace the deadline of a previously accepted read.
    let newer = Observation {
        started: 90,
        slot: 5,
        ..snapshot
    };
    for last in [
        None,
        Some(newer),
        Some(snapshot),
        Some(Observation {
            slot: 256,
            ..snapshot
        }),
    ] {
        assert!(r.observe(5008, times, [Some(newer), last]).is_none());
        assert_eq!(r.schedule(5008, next, false).delay, 2);
    }
    times.shield = 5009;
    r.observe(5009, times, [Some(snapshot)]).unwrap();
    assert!(!r.schedule(5009, next, false).due.observe);
    assert!(r.schedule(5010, next, false).due.observe);
    times.signal = 20;
    let q = r
        .observe(5010, times, [Some(snapshot), Some(newer)])
        .unwrap();
    assert!(q.signal);
    assert_eq!(q.unavailable, [1, 0, 0, 0]);
    assert_eq!(r.schedule(5010, next, false).delay, 10);
    times.source = 3;
    assert_eq!(
        r.observe(5011, times, [Some(snapshot), Some(newer)])
            .unwrap()
            .unavailable,
        [33, 0, 0, 0]
    );
    assert!(!r.observe(5020, times, []).unwrap().signal);
}

#[test]
fn disconnected_or_stale_devices_cannot_keep_secondary_clocks_alive() {
    let mut room = Room::default();
    let times = Samples {
        watch: true,
        receiver: 500,
        tv: 501,
        signal: 8499,
        cast: 8501,
        assistant: 400,
        source: 1,
        ..Default::default()
    };
    let outlet = Observation {
        source: 1,
        started: 8100,
        received: 8200,
        slot: 0,
        power: Power::Off,
    };
    let seen =
        [0, 63, 64, 127, 128, 191, 192, 255].map(|slot| Some(Observation { slot, ..outlet }));
    let q = room.observe(8500, times, seen).unwrap();
    assert!(q.receiver && q.signal && q.tv && !q.cast && !q.assistant);
    assert_eq!(q.unavailable, [1 | (1 << 63); 4]);
    assert_eq!(room.schedule(8500, Deadlines::default(), false).delay, 1);
    let q = room.observe(8501, times, seen).unwrap();
    assert!(!q.receiver && !q.signal && q.tv && q.cast);
    let no_link = Samples {
        watch: false,
        ..times
    };
    let q = room.observe(8501, no_link, []).unwrap();
    assert_eq!(q, Quality::default());
    assert_eq!(room.schedule(8501, Deadlines::default(), false).delay, 250);
}

#[test]
fn receipt_wins_over_poll_and_retired_ticket_cannot_release_the_new_worker() {
    let mut r = Room::default();
    let next = Deadlines {
        watch: true,
        ..Deadlines::default()
    };
    let a = Scene {
        run: 3,
        ticket: 21,
        wake: 250,
    };
    let b = Scene {
        run: 4,
        ticket: 22,
        wake: 260,
    };
    let f = Frame::default();
    let start = r.commit(1, f, a, true);
    assert!(start.change_source && start.dispatch_scene && start.stop_cast);
    assert!(r.queued(3, 21));
    assert!(!r.commit(50, f, a, true).dispatch_scene);
    assert!(!r.schedule(250, next, true).due.scene_poll);
    let replace = r.commit(100, f, b, true);
    assert_eq!(replace.withdraw, 3);
    assert!(replace.dispatch_scene && r.queued(4, 22));
    assert!(!r.delivered(3, 21));
    assert!(!r.delivered(4, 21));
    assert!(r.busy());
    assert!(r.delivered(4, 22));
    assert!(!r.delivered(4, 22));
    assert!(!r.commit(270, f, b, false).dispatch_scene);
    assert!(!r.commit(271, f, b, true).dispatch_scene);
    assert!(!r.queued(4, 22));
    assert!(!r.delivered(4, 22));
    assert!(
        !r.schedule(
            261,
            Deadlines {
                delivery: true,
                ..next
            },
            true
        )
        .due
        .scene_poll
    );
    assert!(r.schedule(261, next, true).due.scene_poll);
    let c = Scene {
        run: 4,
        wake: 321,
        ..Scene::default()
    };
    r.commit(263, f, c, false);
    r.commit(304, f, Scene { wake: 341, ..c }, false);
    assert_eq!(r.schedule(320, next, false).delay, 1);
    r.disconnected();
    let offline = r.schedule(321, Deadlines::default(), true);
    assert!(offline.due.disconnected && !offline.due.scene_poll);
    assert_eq!(r.commit(339, f, Scene::default(), false).withdraw, 4);
    assert!(!r.queued(4, 22));
}

#[test]
fn at_rest_no_controller_work_and_timer_peeks_do_not_consume() {
    let mut r = Room::default();
    let idle = Deadlines::default();
    assert_eq!(
        r.schedule(10, idle, false),
        Schedule {
            delay: 250,
            due: Due::default()
        }
    );
    r.commit(
        80,
        Frame {
            notice_ms: 54,
            moved: true,
            ..Frame::default()
        },
        Scene::default(),
        false,
    );
    let all = Deadlines {
        attempt: 221,
        setup: 130,
        capture: 111,
        password: 190,
        network: 160,
        turns: 144,
        level: 145,
        retry: Some(127),
        ..idle
    };
    assert_eq!(r.schedule(100, all, false).delay, 11);
    assert_eq!(
        r.schedule(
            100,
            Deadlines {
                pending: true,
                ..all
            },
            false
        )
        .delay,
        1
    );
    assert!(r.schedule(135, all, false).due.notice);
    let due = r.schedule(135, all, true).due;
    assert!(due.notice && due.close_setup && due.retry && !due.level);
    assert_eq!(r.schedule(135, idle, false).due, Due::default());
    assert!(r.schedule(144, all, false).due.level);
    assert!(r.schedule(221, all, false).due.cancel_attempt);
    assert_eq!(r.schedule(800, idle, false).delay, 30);
    assert!(r.schedule(830, idle, true).due.flush);
    assert!(!r.schedule(830, idle, true).due.flush);
    r.commit(
        888,
        Frame {
            notice_ms: 50,
            moved: true,
            ..Frame::default()
        },
        Scene::default(),
        false,
    );
    r.restored();
    assert_eq!(r.schedule(3000, idle, true).due, Due::default());
}

#[test]
fn scene_countdown_has_a_reader_revision_but_the_same_controls() {
    let mut room = Room::default();
    room.boot(7);
    let first = present(&mut room, Frame::default());
    let tick = present(
        &mut room,
        Frame {
            clock_changed: true,
            ..Frame::default()
        },
    );
    assert_eq!(
        tick,
        View {
            serial: first.serial + 1,
            ..first
        }
    );
    assert_eq!(present(&mut room, Frame::default()), tick);
    let next = present(
        &mut room,
        Frame {
            clock_changed: true,
            controls_changed: true,
            ..Frame::default()
        },
    );
    assert_eq!(next.controls, tick.controls + 1);
    assert_eq!(next.serial, tick.serial + 1);
}

#[test]
fn conditional_reads_require_the_exact_published_serial() {
    for serial in [0, 1, u64::MAX] {
        let view = View {
            serial,
            ..View::default()
        };
        assert!(view.matches_serial(&serial.to_string()));
        for other in [
            String::new(),
            format!("0{serial}"),
            format!("+{serial}"),
            format!("{serial} "),
            serial.wrapping_add(1).to_string(),
        ] {
            assert!(!view.matches_serial(&other));
        }
    }
}
