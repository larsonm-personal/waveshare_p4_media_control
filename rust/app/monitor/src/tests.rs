use super::*;
use avr_control::owned::{Signal, Zone};
use std::borrow::Cow;

fn zone(name: &str, db: f64) -> Reading {
    Reading {
        zone: Zone {
            power: Power::On,
            input: name.into(),
            db: Some(db),
            ..Zone::default()
        },
        signal: None,
    }
}

#[test]
fn signal_expires_without_erasing_a_fresh_level() {
    let mut poll = Poll::default();
    let mut sample = zone("BD", -48.);
    sample.signal = Some(Signal {
        codec: "PCM".into(),
        ..Signal::default()
    });
    poll.record(sample, 20, 80, false);
    poll.record(zone("BD", -47.), 2120, 2190, true);
    let current = poll.reading(6019).unwrap();
    assert!(matches!(current, Cow::Borrowed(_)));
    assert_eq!(current.signal.as_ref().unwrap().codec, "PCM");
    let zone_only = poll.reading(6020).unwrap();
    assert!(zone_only.signal.is_none());
    assert_eq!(zone_only.zone.db, Some(-47.));
    assert!(poll.reading(8120).is_none());
}

#[test]
fn a_report_started_before_rejoining_the_same_input_is_too_old() {
    let mut dial = Monitor::new(0, Face::default());
    dial.begin(10);
    dial.finish(Some(zone("MPLAY", -50.)), 20, false);
    let mut player = Player {
        status: "Playing".into(),
        ..Player::default()
    };
    player.clock.sampled_at = 40;
    assert_eq!(dial.observe("MPLAY", player.clone(), 40), Match::Attached);
    dial.begin(100);
    dial.finish(None, 120, false);
    assert!(!dial.attached());
    assert!(!dial.poll.due(5119));
    assert!(dial.poll.due(5120));
    dial.begin(5120);
    dial.finish(Some(zone("MPLAY", -46.)), 5140, false);
    assert!(!dial.attached());
    player.read_ms = 60;
    player.clock.sampled_at = 5200;
    assert_eq!(dial.observe("MPLAY", player.clone(), 5200), Match::Waiting);
    player.clock.sampled_at += 1;
    assert_eq!(dial.observe("MPLAY", player, 5201), Match::Attached);
}

#[test]
fn a_late_completion_cannot_revive_a_finished_poll() {
    let mut dial = Monitor::new(0, Face::default());
    dial.begin(50);
    dial.finish(None, 60, false);
    dial.finish(Some(zone("BD", -45.)), 70, false);
    assert_eq!(dial.poll.status(70), Status::Unavailable);
    assert!(!dial.pending());
}
