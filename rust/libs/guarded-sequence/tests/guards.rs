use guarded_sequence::*;
#[test]
fn replacement_does_not_repeat_inherited_write() {
    let mut window = Window::default();
    let limits = Limits::new(100, 2).unwrap();
    let mut slot = Budget::<u8>::default();
    window.start(15, 30, limits);
    assert_eq!(
        window.wait(&mut slot, 30, limits),
        Wait::Until {
            remaining: 185,
            attempt: 1,
            inherited: true
        }
    );
    assert_eq!(
        window.wait(&mut slot, 115, limits),
        Wait::Until {
            remaining: 100,
            attempt: 2,
            inherited: true
        }
    );
    assert_eq!(window.wait(&mut slot, 215, limits), Wait::Failed(2));
    assert_eq!(slot.key(), None);
    assert!(!window.running());
}
#[test]
fn late_confirmation_cannot_refund_attempts() {
    let mut w = Window::default();
    let limits = Limits::new(100, 3).unwrap();
    let mut pending = Budget::<u8>::default();
    w.start(0, 500, limits);
    w.begin_poll();
    assert_eq!(
        pending.advance(9, false, true, None, 0, limits),
        Next::Write
    );
    assert_eq!(
        w.wait(&mut pending, 205, limits),
        Wait::Until {
            remaining: 95,
            attempt: 3,
            inherited: false
        }
    );
    assert_eq!(
        pending.advance(9, true, true, Some(Sample::default()), 210, limits),
        Next::Read
    );
    let fresh = Sample {
        started: Some(220),
        stable: 221,
    };
    assert_eq!(
        pending.advance(9, true, true, Some(fresh), 225, limits),
        Next::Write
    );
    assert_eq!(
        pending.advance(9, true, true, Some(fresh), 325, limits),
        Next::Exhausted
    );
    w.cancel();
    assert_eq!(w.wait(&mut pending, 350, limits), Wait::Done);
}
#[test]
fn chronology_and_extremes() {
    let sample = Sample {
        started: Some(9),
        stable: 13,
    };
    assert!(!sample.fresh(10, 5));
    assert!(sample.fresh(13, 5));
    assert!(!sample.fresh(14, 5));
    assert!(Limits::new(0, 1).is_none());
    assert!(Limits::new(1, 0).is_none());
    assert_eq!(Limits::new(u64::MAX, 3).unwrap().duration(), u64::MAX);
}
