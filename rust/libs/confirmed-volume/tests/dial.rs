use confirmed_volume::{Batch::*, Command::*, *};

const LIMITS: Limits = Limits {
    floor: -160,
    ceiling: -60,
    step: 1,
};
fn value(half_db: i32) -> Level {
    Level {
        half_db,
        muted: false,
    }
}
fn dial() -> Dial {
    let mut d = Dial::new(LIMITS).unwrap();
    d.observe(value(-90), 0, 0);
    d
}

#[test]
fn batch_and_early_poll() {
    let mut d = dial();
    assert!(d.turn(-1, 1));
    assert_eq!(d.deadline(), Some(76));
    assert_eq!(d.next(75, Collecting), None);
    assert_eq!(d.next(76, Collecting), Some(Volume(-91)));
    assert_eq!(d.deadline(), Some(1276));
    assert!(d.turn(3, 80) && d.turn(-1, 89));
    assert_eq!(d.target(), Some(value(-89)));
    d.observe(value(-91), 76, 90);
    assert!(d.waiting());
    d.observe(value(-90), 100, 110);
    assert_eq!(d.next(250, Complete), None);
    d.observe(value(-91), 251, 265);
    assert_eq!(d.next(265, Collecting), Some(Volume(-89)));
    d.observe(value(-89), 300, 305);
    assert!(!d.pending());
    assert!(d.turn(-4, 310) && d.turn(4, 320));
    assert_eq!(d.next(500, Collecting), None);
}

#[test]
fn bounds_and_mute_order() {
    let mut d = dial();
    d.observe(value(-62), 1, 1);
    assert!(d.turn(i32::MAX, 2));
    assert_eq!(d.next(2, Complete), Some(Volume(-60)));
    d.observe(value(-60), 3, 4);
    assert!(!d.turn(1, 90));
    assert!(d.turn(i32::MIN, 91));
    assert!(d.set_muted(true, 92));
    assert_eq!(d.next(92, Collecting), Some(Mute(true)));
    d.observe(
        Level {
            muted: true,
            ..value(-60)
        },
        100,
        100,
    );
    assert!(d.set_muted(false, 101));
    assert_eq!(d.next(110, Collecting), None);
    assert_eq!(d.next(166, Collecting), Some(Volume(-66)));
    d.observe(
        Level {
            muted: true,
            ..value(-66)
        },
        200,
        210,
    );
    assert_eq!(d.next(210, Collecting), Some(Mute(false)));
    d.observe(value(-66), 300, 310);
    assert!(!d.set_muted(false, 311));
    d.observe(value(-159), 320, 320);
    assert!(d.turn(-8, 321));
    assert_eq!(d.next(400, Collecting), Some(Volume(-160)));
    d.observe(
        Level {
            muted: true,
            ..value(-26)
        },
        410,
        410,
    );
    assert!(!d.set_muted(false, 420) && !d.turn(1, 430));
    assert_eq!(d.next(600, Collecting), None);
}

#[test]
fn reset_staleness_and_timeouts() {
    let mut d = dial();
    assert!(!d.turn(-1, STALE_MS));
    assert_eq!(d.confirmed(), None);
    d.observe(value(-100), STALE_MS, STALE_MS);
    assert_eq!(d.confirmed(), None);
    d.observe(value(-100), 3100, 3100);
    assert!(d.turn(2, 3101));
    assert_eq!(d.next(3101, Complete), Some(Volume(-98)));
    assert!(d.turn(1, 3102));
    assert!(d.next(4300, Collecting).is_none() && d.waiting());
    d.observe(value(-98), 3200, 4301);
    assert!(!d.waiting() && !d.pending());
    assert_eq!(d.confirmed(), None);
    d.observe(value(-98), 4302, 4301);
    assert_eq!(d.confirmed(), None);
    d.observe(value(-96), 4303, 4304);
    d.observe(value(-97), 4302, 4306);
    assert_eq!(d.confirmed(), Some(value(-96)));
    assert!(!d.turn(2, 4100));
    assert_eq!(d.confirmed(), None);
}

#[test]
fn outside_control_wins() {
    let mut d = dial();
    assert!(d.turn(2, 10));
    assert_eq!(d.next(100, Collecting), Some(Volume(-88)));
    assert!(d.turn(1, 110));
    d.observe(value(-105), 140, 180);
    assert_eq!(d.target(), Some(value(-105)));
    assert_eq!(d.next(200, Collecting), None);
    d.observe(value(-89), 5000, 5001);
    assert_eq!(d.confirmed(), Some(value(-89)));
    assert!(d.turn(-1, 5002));
    d.observe(value(-88), 8100, 8200);
    assert!(!d.pending());
    assert_eq!(d.confirmed(), None);
}

#[test]
fn only_the_requested_wake_read_can_share_the_wake_timestamp() {
    let mut d = dial();
    assert!(d.wake_turn(-1, 100));
    d.observe(value(-82), 100, 130);
    d.observe_wake_reply(value(-84), 99, 150);
    d.observe_wake_reply(value(-86), 201, 200);
    assert_eq!(d.confirmed(), None);
    d.observe_wake_reply(value(-94), 100, 813);
    assert_eq!(d.next(813, Complete), Some(Volume(-95)));
    d.observe_wake_reply(value(-95), 814, 815);
    assert!(d.waiting());
    d.reset(820);
    d.observe_wake_reply(value(-95), 821, 822);
    assert_eq!(d.confirmed(), None);
}

#[test]
fn wake_needs_fresh_source() {
    let mut d = Dial::new(LIMITS).unwrap();
    assert!(!d.wake_turn(1, 0));
    d.observe(value(-90), 1, 1);
    assert!(d.wake_turn(-1, 60000));
    d.observe(value(-90), 59990, 60040);
    assert_eq!(d.next(60100, Collecting), None);
    assert!(!d.set_muted(true, 60101));
    d.observe(value(-100), 60010, 60300);
    assert_eq!(d.next(60300, Collecting), Some(Volume(-101)));
    assert!(!d.wake_turn(1, 60302));
    d.observe(value(-101), 60310, 60410);
    assert!(d.wake_turn(1, 61000));
    assert!(d.turn(-1, 61010));
    d.observe(value(-84), 61020, 61100);
    assert_eq!(d.next(61101, Collecting), None);
    assert!(d.wake_turn(i32::MAX, 62000));
    assert_eq!(d.wake_delta(), Some(6));
    d.observe(value(-62), 62001, 62002);
    assert_eq!(d.next(62074, Collecting), None);
    assert_eq!(d.next(62075, Collecting), Some(Volume(-60)));
    d.reset(63000);
    d.observe(value(-90), 63001, 63002);
    assert!(d.wake_turn(1, 64000));
    assert!(d.turn(1, 65199));
    assert_eq!(d.next(65200, Collecting), None);
    d.observe(value(-80), 64100, 65300);
    assert_eq!(d.confirmed(), None);
    d.observe(value(-80), 65301, 65302);
    assert_eq!(d.next(65400, Collecting), None);
    assert!(d.wake_turn(1, 66000));
    d.reset(66001);
    d.observe(value(-110), 66002, 66003);
    assert_eq!(d.next(66200, Collecting), None);
    assert!(d.wake_turn(1, 67000));
    // Expiry applies even if there was no tick while the poll was in flight.
    d.observe(value(-90), 67001, 68200);
    assert_eq!(d.wake_delta(), None);
    assert_eq!(d.next(68200, Collecting), None);
}

#[test]
fn invalid_limits_and_step_grid() {
    for limits in [
        Limits { step: 0, ..LIMITS },
        Limits { step: 7, ..LIMITS },
        Limits {
            ceiling: -160,
            ..LIMITS
        },
    ] {
        assert!(Dial::new(limits).is_none());
    }
    let mut d = Dial::new(Limits { step: 3, ..LIMITS }).unwrap();
    d.observe(value(-84), 0, 0);
    assert!(d.turn(1, 1));
    assert_eq!(d.next(100, Collecting), Some(Volume(-81)));
    d.observe(value(-161), 120, 140);
    assert!(!d.pending());
    assert!(d.confirmed().is_none());
}

#[test]
fn fresh_receiver_readback_completes_one_detent() {
    let mut d = Dial::new(Limits {
        ceiling: -50,
        ..LIMITS
    })
    .unwrap();
    assert!(!d.turn(1, 0));
    d.observe(value(-80), 1, 2);
    assert!(d.turn(-1, 4));
    assert_eq!(d.next(5, Complete), Some(Volume(-81)));
    assert_eq!(d.next(6, Complete), None);
    assert!(d.waiting());
    d.observe(value(-81), 6, 7);
    assert!(!d.waiting());
    assert_eq!(d.confirmed(), Some(value(-81)));
}

#[test]
fn every_level_and_extreme_directions() {
    for at in -160..=-60 {
        for steps in [i32::MIN, -7, -1, 0, 1, 7, i32::MAX] {
            let mut d = dial();
            d.observe(value(at), 5, 5);
            let goal = (at + steps.clamp(-6, 6)).clamp(-160, -60);
            assert_eq!(d.turn(steps, 6), goal != at);
            assert_eq!(d.next(6, Complete), (goal != at).then_some(Volume(goal)));
            assert_eq!(d.next(7, Complete), None);
        }
    }
}
