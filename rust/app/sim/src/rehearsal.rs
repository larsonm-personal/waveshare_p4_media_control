//! Encoder and fake receiver used by the display-only rigs. The same
//! confirmed-volume library owns the batch, target and readback. There is no
//! device ticket. A poll can only produce a change to the simulated zone.
#[cfg(feature = "hid")]
pub mod hid;
use confirmed_volume::{Batch, Dial, Limits};
pub use confirmed_volume::{Command, Level, STALE_MS, TIMEOUT_MS};

#[derive(Clone, Copy)]
pub enum Event {
    Select { floor: i32, ceiling: i32 },
    Clear,
    Turn { steps: i32, waking: bool },
    Toggle,
    Poll(Option<Level>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Display {
    pub confirmed: Option<Level>,
    pub target: Option<Level>,
    pub wake: Option<i32>,
    pub waiting: bool,
    pub pending: bool,
    pub accepted: bool,
    pub change: Option<Command>,
}

#[derive(Clone, Copy, Default)]
pub struct Encoder {
    volume: Option<Dial>,
}

impl Encoder {
    pub fn update(&mut self, event: Event, now: u64) -> Option<Display> {
        if let Event::Select { floor, ceiling } = event {
            // Replacing the selected source invalidates even an unconfirmed
            // command. The next sample may be from this very same tick.
            self.volume = Dial::new(Limits {
                floor,
                ceiling,
                step: 1,
            });
            return self.volume.map(|_| Display::default());
        }
        let dial = self.volume.as_mut()?;
        let mut display = Display::default();
        match event {
            Event::Select { .. } => return None,
            Event::Clear => dial.reset(now),
            Event::Turn { steps, waking } => {
                display.accepted = if waking {
                    dial.wake_turn(steps, now)
                } else {
                    dial.turn(steps, now)
                };
            }
            Event::Toggle => {
                display.accepted = dial
                    .target()
                    .is_some_and(|level| dial.set_muted(!level.muted, now));
            }
            Event::Poll(reading) => {
                if let Some(level) = reading {
                    dial.observe(level, now, now);
                }
                display.change = dial.next(now, Batch::Collecting);
            }
        }
        display.confirmed = dial.confirmed();
        display.target = dial.target();
        display.waiting = dial.waiting();
        display.wake = dial.wake_delta();
        display.pending = dial.pending();
        Some(display)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Event::*;
    fn sample(db: i32) -> Event {
        Poll(Some(Level {
            half_db: db,
            muted: false,
        }))
    }
    const RANGE: Event = Select {
        floor: -160,
        ceiling: -60,
    };

    #[test]
    fn delayed_reply_never_replays_or_crosses_a_source_change() {
        let mut e = Encoder::default();
        assert!(e.update(sample(-70), 0).is_none());
        e.update(RANGE, 1);
        e.update(sample(-70), 1);
        assert!(
            e.update(
                Turn {
                    steps: 13,
                    waking: false
                },
                10
            )
            .unwrap()
            .accepted
        );
        assert_eq!(e.update(Poll(None), 84).unwrap().change, None);
        let first = e.update(Poll(None), 85).unwrap();
        assert_eq!(first.change, Some(Command::Volume(-64)));
        assert!(first.waiting);
        assert_eq!(
            e.update(Poll(None), 85 + TIMEOUT_MS).unwrap(),
            Display::default()
        );
        assert_eq!(e.update(sample(-64), 1300).unwrap().change, None);
        assert!(e.update(Toggle, 1310).unwrap().pending);
        e.update(RANGE, 1310);
        assert_eq!(e.update(sample(-77), 1310).unwrap().change, None);
    }

    #[test]
    fn wake_uses_new_observation_and_collects_reversal() {
        let mut e = Encoder::default();
        e.update(RANGE, 0);
        e.update(sample(-90), 0);
        let wake = e
            .update(
                Turn {
                    steps: 4,
                    waking: true,
                },
                60_000,
            )
            .unwrap();
        assert_eq!(wake.wake, Some(4));
        assert_eq!(wake.confirmed, None);
        e.update(
            Turn {
                steps: -1,
                waking: false,
            },
            60_020,
        );
        let first = e.update(sample(-70), 60_300).unwrap();
        assert_eq!(first.change, Some(Command::Volume(-67)));
        let external = e.update(sample(-93), 60_450).unwrap();
        assert_eq!(external.change, None);
        assert!(!external.pending);
        e.update(Clear, 60_460);
        assert!(e.update(sample(-65), 60_460).unwrap().confirmed.is_none());
    }
}
