use confirmed_volume::{Batch, Command, Dial, Level, Limits};

fn main() {
    let mut dial = Dial::new(Limits {
        floor: -160,
        ceiling: -60,
        step: 1,
    })
    .unwrap();
    dial.observe(
        Level {
            half_db: -80,
            muted: false,
        },
        0,
        10,
    );
    assert!(dial.turn(-1, 100));
    assert_eq!(dial.next(100, Batch::Complete), Some(Command::Volume(-81)));
    dial.observe(
        Level {
            half_db: -81,
            muted: false,
        },
        150,
        180,
    );
    assert!(!dial.pending());
    println!("Confirmed {:?}", dial.confirmed());
}
