use guarded_sequence::{Gate, Sample, hold};
fn main() {
    let lock = Sample {
        started: Some(100),
        stable: 95,
    };
    let closed = Sample {
        started: Some(120),
        stable: 110,
    };
    let dependencies = [("door", closed), ("lock", lock)];
    assert_eq!(hold(dependencies.into_iter(), 10, 115), Gate::Wait(5));
    assert_eq!(hold(dependencies.into_iter(), 10, 120), Gate::Read("lock"));
    let checked = Sample {
        started: Some(121),
        ..lock
    };
    assert_eq!(
        hold([("door", closed), ("lock", checked)].into_iter(), 10, 122),
        Gate::Open
    );
}
