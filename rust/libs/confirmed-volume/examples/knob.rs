use confirmed_volume::{Batch, Command, Dial, Level, Limits};

fn main() {
    let mut knob = Dial::new(Limits {
        floor: -160,
        ceiling: -60,
        step: 3,
    })
    .unwrap();
    knob.observe(
        Level {
            half_db: -90,
            muted: false,
        },
        1,
        2,
    );
    assert!(knob.wake_turn(-1, 4000));
    knob.observe(
        Level {
            half_db: -80,
            muted: true,
        },
        4010,
        4020,
    );
    assert_eq!(
        knob.next(4075, Batch::Collecting),
        Some(Command::Volume(-83))
    );
}
