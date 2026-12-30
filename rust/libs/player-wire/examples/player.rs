use player_wire::{Prefix, android::Status, frame};

fn main() {
    let tv = Status {
        on: Some(true),
        features: 2,
        revision: 5,
        ..Status::default()
    };
    assert!(tv.keys().any(|k| k == "up"));
    assert!(!tv.keys().any(|k| k == "play"));
    let mut out = [0; 32];
    let n = tv.press("up", 5, &mut out).unwrap().unwrap();
    assert_eq!(frame(&out[..n], Prefix::Varint).unwrap(), Some(1..n));
    assert_eq!(tv.press("up", 4, &mut out), Ok(None));
}
