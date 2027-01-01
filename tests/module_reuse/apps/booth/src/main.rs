//! A photo booth with a round self-timer. Coordinates are pixels from
//! the center. All times are milliseconds on the booth's own clock.
use guarded_sequence::{Budget, Gate, Limits, Next, Sample, Wait, Window, hold};
use touch_regions::{
    Point,
    controls::{Zone, midpoint},
};

const BUTTONS: [(Zone, u64); 3] = [
    (Zone::Sector(42, 112, 285, 75), 2000),
    (Zone::Sector(42, 112, 105, 255), 5000),
    (Zone::Disc(Point { x: 0, y: 0 }, 32), 0), // Cancel
];

#[derive(Debug, PartialEq)]
enum Step {
    Idle,
    Wait(u64),
    ReadFocus,
    Expose(u32),
    CheckFile,
    Expired,
}

#[derive(Default)]
struct Booth {
    ticket: u32,
    armed: u64,
    delay: u64,
    run: Window,
    shutter: Budget<u32>,
}

fn limit() -> Limits {
    // Never repeat an exposure if its confirmation goes missing.
    Limits::new(800, 1).unwrap()
}

impl Booth {
    fn tap(&mut self, down: Point, up: Point, now: u64) -> Option<u32> {
        let (_, delay) = BUTTONS
            .into_iter()
            .find(|(area, _)| area.contains(down) && area.contains(up))?;
        if self.run.running() && self.shutter.sent() {
            return None; // A tap cannot undo a photograph already taken.
        }
        if delay == 0 {
            self.run.cancel();
            return None;
        }
        self.ticket += 1;
        self.armed = now;
        self.delay = delay;
        self.shutter = Budget::default();
        self.run.start(now, delay + 3000, limit());
        self.run.begin_poll();
        Some(self.ticket)
    }

    // The focus monitor resets stable on a loss of focus. Missing focus
    // is represented by Sample::default(). Never credit time before arming.
    fn observe(&mut self, ticket: u32, now: u64, mut focused: Sample) -> Step {
        if !self.run.running() || ticket != self.ticket {
            return Step::Idle;
        }
        if self.run.expired(now) {
            self.run.cancel();
            return Step::Expired;
        }
        if !self.shutter.sent() {
            focused.stable = focused.stable.max(self.armed);
            if !focused.fresh(now, 250) {
                return Step::ReadFocus;
            }
            match hold([("focus", focused)].into_iter(), self.delay, now) {
                Gate::Wait(ms) => return Step::Wait(ms),
                Gate::Read(_) => return Step::ReadFocus,
                Gate::Open => {}
            }
        }
        match self.shutter.advance(ticket, true, true, None, now, limit()) {
            Next::Write => Step::Expose(ticket),
            Next::Confirm | Next::Read => Step::CheckFile,
            Next::Exhausted => {
                self.run.cancel();
                Step::Expired
            }
        }
    }

    fn saved(&mut self, ticket: u32, now: u64) -> bool {
        if !self.run.running() || self.shutter.key() != Some(ticket) || !self.shutter.sent() {
            return false;
        }
        // File delivery can race the timer. Check the deadline even when
        // no other event has advanced the timer since the exposure.
        let in_time = matches!(
            self.run.wait(&mut self.shutter, now, limit()),
            Wait::Until { .. }
        );
        self.run.cancel();
        in_time
    }
}

fn main() {
    let short = midpoint(285, 75, 75);
    let long = midpoint(105, 255, 75);
    let cancel = Point::default();
    let mut booth = Booth::default();
    let focused = |started, stable| Sample {
        started: Some(started),
        stable,
    };

    assert_eq!(booth.tap(short, long, 50), None);
    let first = booth.tap(short, short, 100).unwrap();
    assert_eq!(booth.observe(first, 100, focused(100, 0)), Step::Wait(2000));
    booth.tap(cancel, cancel, 500);
    assert_eq!(booth.observe(first, 600, focused(600, 0)), Step::Idle);
    println!("2 s cancelled");

    let shot = booth.tap(long, long, 1000).unwrap();
    assert_eq!(booth.observe(first, 2100, focused(2100, 0)), Step::Idle);
    assert_eq!(
        booth.observe(shot, 6000, focused(6000, 1300)),
        Step::Wait(300)
    );
    assert_eq!(
        booth.observe(shot, 6300, focused(6299, 1300)),
        Step::ReadFocus
    );
    assert_eq!(
        booth.observe(shot, 6310, focused(6301, 1300)),
        Step::Expose(shot)
    );
    assert_eq!(
        booth.observe(shot, 6400, Sample::default()),
        Step::CheckFile
    );
    assert!(!booth.saved(first, 6500));
    assert!(booth.saved(shot, 6600));
    assert!(!booth.saved(shot, 6600));
    println!("5 s in focus, one photograph saved");

    let lost = booth.tap(short, short, 7000).unwrap();
    assert_eq!(
        booth.observe(lost, 9000, focused(9000, 7000)),
        Step::Expose(lost)
    );
    assert_eq!(
        booth.observe(lost, 9800, focused(9800, 7000)),
        Step::Expired
    );
    assert_eq!(booth.observe(lost, 9900, focused(9900, 7000)), Step::Idle);
    println!("No confirmation, check the file before a new exposure");

    let late = booth.tap(short, short, 10000).unwrap();
    assert_eq!(
        booth.observe(late, 12000, focused(12000, 10000)),
        Step::Expose(late)
    );
    assert!(!booth.saved(late, 12800));
}
