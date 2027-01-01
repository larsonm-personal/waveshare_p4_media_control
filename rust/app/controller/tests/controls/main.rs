//! Live equipment actions with a deterministic clock and receiver.
use avr_control::Compression;
use avr_control::owned::{Reading, Signal, Zone};
use puck_config::{Equipment, files::factory};
use puck_controller::live::*;
use puck_room::{self as room, Log};
mod buttons;
mod display;
mod levels;

fn receiver() -> Reading {
    Reading {
        zone: Zone {
            power: avr_control::Power::On,
            input: "Media Player".into(),
            db: Some(-45.),
            muted: Some(false),
            mode: "Auto".into(),
        },
        signal: Some(Signal {
            codec: "Dolby Digital".into(),
            loudness: Some(true),
            compression: Some(Compression::Off),
            ..Default::default()
        }),
    }
}

#[test]
fn receiver_values_must_fit_the_display_and_control_grid() {
    let mut r = receiver();
    for db in [-40.25, -80.5, 18.5, f64::NAN] {
        r.zone.db = Some(db);
        assert!(!room::valid_reading(&r));
    }
    r.zone.db = Some(-80.);
    r.zone.input = "a".repeat(256);
    assert!(room::valid_reading(&r));
    r.zone.input.push('a');
    assert!(!room::valid_reading(&r));
    r.zone.input = "BD".into();
    r.zone.mode = "bad\0text".into();
    assert!(!room::valid_reading(&r));
    r.zone.mode = "Stereo".into();
    r.signal.as_mut().unwrap().codec = "a".repeat(257);
    assert!(!room::valid_reading(&r));
}
