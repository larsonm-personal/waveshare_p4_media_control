//! A receiver monitor driven entirely by supplied observations.
use avr_control::{
    Power,
    owned::{Reading, Zone},
};
use puck_dial::model::Face;
use puck_monitor::{Monitor, Status};

fn main() {
    let mut display = Monitor::new(0, Face::default());
    let sample = Reading {
        zone: Zone {
            power: Power::On,
            input: "BD".into(),
            db: Some(-42.5),
            muted: Some(false),
            ..Zone::default()
        },
        signal: None,
    };
    display.begin(100);
    display.finish(Some(sample), 125, false);
    assert_eq!(display.face.source, "BD");
    assert_eq!(display.poll.status(125), Status::Zone);
    println!("{} at {} dB", display.face.source, display.face.volume);

    // No new data. The deadline is relative to the start of the read.
    display.tick(6100);
    assert_eq!(display.poll.status(6100), Status::Expired);
    assert!(display.poll.reading(6100).is_none());
    println!("{}", display.face.notice);
}
