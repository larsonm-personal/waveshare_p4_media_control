use home_observer::{Outcome, Schedule};

fn main() {
    let mut timer = Schedule::default();
    assert!(timer.due(100));
    timer.record(Outcome::Ok, 100, 300);
    assert_eq!(timer.next_poll(), 5300);
    assert!(timer.current(12099));
    assert!(!timer.current(12100));
    let late = timer.record(Outcome::Ok, 13000, 25000);
    assert!(late.expired);
    assert_eq!(timer.next_poll(), 27000);
}
