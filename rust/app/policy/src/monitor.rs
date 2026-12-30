//! Optional diagnostics. No event here can issue equipment commands.
//! Login, report bytes, HEOS payloads and clients remain native.
use crate::routing::Pins;
use crate::scene::Power;

const MAX_CAST_AGE: u64 = 8000;
const ARM_MS: u64 = 600_000;
const RECORD_MS: u64 = 60_000;
const RETAIN_MS: u64 = 900_000;
pub const SAMPLES: u32 = 128;
pub const CHANGES: u32 = 256;

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Watch(Pins),
    Update { route: Pins, sampled: u64 },
    Stop,
    Start { compare: bool },
    Receiver { sampled: u64, power: Power },
    Comparison { sampled: u64 },
    Tick,
    Finish,
    Discard,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Waiting,
    Recording,
    Finished,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub phase: Phase,
    pub origin: u64,
    pub until: u64,
    pub expires: u64,
    pub samples: u32,
    pub changes: u32,
    pub watching: bool,
}

#[derive(Default)]
pub struct Diagnostics {
    cast: Option<(Pins, u64)>,
    report: Report,
    compare: bool,
    last: u64,
}

impl Diagnostics {
    pub(crate) fn stop_watching(&mut self) {
        self.cast = None;
    }

    /// A Cast status is meaningful only on its original live route. A
    /// disconnected observer never reconnects itself or substitutes a player.
    pub fn advance(&mut self, now: u64, event: Event) -> Report {
        use Event::*;
        match event {
            Watch(route)
                if self.cast.is_none()
                    && route.config != 0
                    && route.receiver != 0
                    && route.shield != 0 =>
            {
                self.cast = Some((route, now));
            }
            Update { route, sampled } => {
                if let Some((pins, start)) = self.cast
                    && (pins != route
                        || sampled > now
                        || (sampled != 0 && sampled < start)
                        || now.saturating_sub(sampled.max(start)) > MAX_CAST_AGE)
                {
                    self.cast = None;
                }
            }
            Stop => self.stop_watching(),
            Watch(_) => {}
            _ => self.capture(now, event),
        }
        Report {
            watching: self.cast.is_some(),
            ..self.report
        }
    }

    fn capture(&mut self, now: u64, event: Event) {
        use Event::*;
        use Phase::*;
        let r = &mut self.report;
        if r.phase != Idle && (now >= r.expires || matches!(event, Discard)) {
            *r = Report::default();
            self.last = 0;
            self.compare = false;
        }
        if r.phase == Idle {
            if let Start { compare } = event {
                self.compare = compare;
                r.phase = Waiting;
                r.origin = now;
                r.until = now.saturating_add(ARM_MS);
                r.expires = now.saturating_add(RETAIN_MS);
            }
            return;
        }
        if r.phase == Finished || now >= r.until || matches!(event, Finish) {
            r.phase = Finished;
            return;
        }
        match event {
            Receiver { sampled, power }
                if sampled > self.last && sampled >= r.origin && sampled <= now =>
            {
                if r.phase == Waiting {
                    if power != Power::On || now - sampled >= RECORD_MS {
                        return;
                    }
                    r.phase = Recording;
                    r.origin = sampled;
                    r.until = sampled.saturating_add(RECORD_MS);
                }
                self.last = sampled;
                r.samples += 1;
                if power == Power::Off || r.samples == SAMPLES {
                    r.phase = Finished;
                }
            }
            Comparison { sampled }
                if self.compare
                    && r.phase == Recording
                    && sampled >= r.origin
                    && sampled <= now
                    && r.changes < CHANGES =>
            {
                r.changes += 1;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Event::*;

    #[test]
    fn route_loss_or_staleness_stops_only_the_observer() {
        let pin = Pins {
            config: 1,
            receiver: 2,
            shield: 3,
            ..Pins::default()
        };
        let mut d = Diagnostics::default();
        assert!(!d.advance(1, Watch(Pins::default())).watching);
        assert!(d.advance(10, Watch(pin)).watching);
        let capture = d.advance(11, Start { compare: false });
        assert!(capture.watching);
        let a = d.advance(
            8010,
            Update {
                route: pin,
                sampled: 0,
            },
        );
        assert!(a.watching);
        let b = d.advance(
            8011,
            Update {
                route: pin,
                sampled: 0,
            },
        );
        assert!(!b.watching);
        assert_eq!(a.phase, b.phase);
        for route in [
            Pins { receiver: 4, ..pin },
            Pins { tv: 5, ..pin },
            Pins { shield: 4, ..pin },
            Pins { config: 6, ..pin },
        ] {
            assert!(d.advance(9000, Watch(pin)).watching);
            assert!(
                !d.advance(
                    9001,
                    Update {
                        route,
                        sampled: 9001
                    }
                )
                .watching
            );
            assert!(
                !d.advance(
                    9002,
                    Update {
                        route: pin,
                        sampled: 9002
                    }
                )
                .watching
            );
        }
        assert!(d.advance(9200, Watch(pin)).watching);
        assert!(d.advance(9201, Discard).watching);
        assert!(!d.advance(9202, Stop).watching);
    }

    fn on(sampled: u64) -> Event {
        Receiver {
            sampled,
            power: Power::On,
        }
    }

    #[test]
    fn distinct_reads_with_one_minute_from_first_on_and_fixed_retention() {
        let mut d = Diagnostics::default();
        let arm = d.advance(10, Start { compare: true });
        assert_eq!(arm.until, 600010);
        assert_eq!(d.advance(12, Start { compare: false }), arm);
        assert_eq!(d.advance(12, on(9)), arm);
        assert_eq!(d.advance(12, on(13)), arm);
        assert_eq!(
            d.advance(
                14,
                Receiver {
                    sampled: 14,
                    power: Power::Off
                }
            ),
            arm
        );
        let r = d.advance(20, on(19));
        assert_eq!(r.until, 60019);
        assert_eq!(d.advance(21, on(19)), r);
        assert_eq!(d.advance(23, Comparison { sampled: 18 }), r);
        assert_eq!(d.advance(24, Comparison { sampled: 23 }).changes, 1);
        let done = d.advance(60019, on(60019));
        assert_eq!((done.phase, done.samples), (Phase::Finished, 1));
        assert_eq!(d.advance(900009, Tick), done);
        assert_eq!(d.advance(900010, Tick), Report::default());
    }

    #[test]
    fn limits_discard_and_optional_comparison_are_independent() {
        let mut d = Diagnostics::default();
        for compare in [true, false] {
            d.advance(1, Start { compare });
            d.advance(2, on(2));
            for t in 3..400 {
                d.advance(t, Comparison { sampled: t });
            }
            assert_eq!(
                d.advance(401, Tick).changes,
                if compare { CHANGES } else { 0 }
            );
            for t in 402..550 {
                d.advance(t, on(t));
            }
            let r = d.advance(550, Tick);
            assert_eq!((r.phase, r.samples), (Phase::Finished, SAMPLES));
            assert_eq!(d.advance(551, Discard), Report::default());
        }
        d.advance(1, Start { compare: false });
        assert_eq!(d.advance(600001, Tick).phase, Phase::Finished);
        d.advance(600002, Discard);
        d.advance(600003, Start { compare: false });
        d.advance(600004, on(600004));
        let off = d.advance(
            600005,
            Receiver {
                sampled: 600005,
                power: Power::Off,
            },
        );
        assert_eq!((off.phase, off.samples), (Phase::Finished, 2));
    }
}
