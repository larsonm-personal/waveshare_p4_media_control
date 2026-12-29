use guarded_sequence::{Budget, Gate, Limits, Next, Sample, hold};
fn main() {
    let limits = Limits::new(100, 2).unwrap();
    let mut outlet = Budget::<u8>::default();
    let interlock = Sample {
        started: Some(35),
        stable: 10,
    };
    assert_eq!(hold([(1, interlock)].into_iter(), 20, 35), Gate::Open);
    assert_eq!(
        outlet.advance(1, false, true, Some(interlock), 35, limits),
        Next::Write
    );
    assert_eq!(
        outlet.advance(1, true, true, Some(interlock), 90, limits),
        Next::Confirm
    );
    assert_eq!(
        outlet.advance(1, true, true, Some(interlock), 135, limits),
        Next::Read
    );
}
