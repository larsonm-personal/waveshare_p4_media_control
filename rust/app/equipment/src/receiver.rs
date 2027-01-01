//! A zone-only poll may carry the last diagnostic snapshot, but it never
//! extends its lifetime. Network I/O and the room use the same reading.
use super::{Sample, Snapshot};
use crate::prelude::*;
use denon_client::{Power, Reading};
use puck_room::device::public_reading;
use std::{borrow::Cow, sync::Arc};

#[derive(Clone, PartialEq)]
pub struct ReceiverSample {
    pub model: Arc<str>,
    pub reading: Arc<Reading>,
}

impl Sample {
    /// A level or player preflight may carry the last diagnostics for
    /// display. A recording can only claim what the worker read this time.
    pub fn recorded_receiver(&self) -> Option<Cow<'_, Reading>> {
        let reading = &self.receiver()?.reading;
        Some(
            if reading.signal.is_some() && self.signal_at != self.sampled {
                Cow::Owned(Reading {
                    zone: reading.zone.clone(),
                    signal: None,
                })
            } else {
                Cow::Borrowed(reading)
            },
        )
    }
}

#[derive(Default)]
pub struct ReceiverPoll {
    model: Arc<str>,
    revision: u32,
    session: Option<u64>,
}

impl ReceiverPoll {
    pub fn reset(&mut self, model: &str) {
        self.model = model.into();
        self.session = None;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Publish the sample and return the delay before the next complete poll.
    pub fn publish(
        &mut self,
        sample: &mut Sample,
        reading: Option<Reading>,
        started: u64,
        received: u64,
        zone_only: bool,
        session: Option<u64>,
    ) -> u32 {
        let continuous = session.is_some() && self.session == session;
        self.session = session;
        let previous = match std::mem::take(&mut sample.snapshot) {
            Snapshot::Receiver(old) => Some(old),
            _ => None,
        };
        let diagnostics = sample.signal_at;
        let same = previous
            .as_ref()
            .zip(reading.as_ref())
            .is_some_and(|(a, b)| a.reading.zone.same_source(&b.zone));
        if !same && (previous.is_some() || reading.is_some()) {
            self.revision = self.revision.wrapping_add(1);
        }
        *sample = Sample {
            sampled: started,
            received,
            source: self.revision,
            ..Sample::default()
        };
        let Some(mut current) = reading else {
            return 4000;
        };
        let carry = zone_only && same && continuous;
        let reading = match previous {
            Some(old) if carry && old.reading.zone == current.zone => old.reading,
            Some(old) if carry => {
                current.signal = old.reading.signal.clone();
                Arc::new(current)
            }
            Some(old) if *old.reading == current => old.reading,
            _ => Arc::new(current),
        };
        if reading.signal.is_some() {
            sample.signal_at = if carry { diagnostics } else { started };
        }
        sample.snapshot = Snapshot::Receiver(ReceiverSample {
            reading,
            model: self.model.clone(),
        });
        if zone_only && (sample.signal_at == 0 || received.saturating_sub(sample.signal_at) >= 3000)
        {
            250
        } else {
            2000
        }
    }
}

#[derive(Default, PartialEq)]
pub(super) enum Displayed {
    #[default]
    Missing,
    Stale,
    Unavailable,
    Current {
        sample: ReceiverSample,
        expired_signal: bool,
    },
}

impl Displayed {
    pub fn next(&self, sample: Option<&Sample>, live: bool, signal: bool) -> Self {
        let Some(sample) = sample else {
            return Self::Missing;
        };
        if !live {
            return Self::Stale;
        }
        let Some(current) = sample.receiver() else {
            return Self::Unavailable;
        };
        let expired_signal = !signal && current.reading.signal.is_some();
        let mut sample = current.clone();
        if expired_signal {
            if let Self::Current {
                sample: old,
                expired_signal: true,
            } = self
                && old.reading.zone == current.reading.zone
            {
                sample.reading = old.reading.clone();
            } else {
                sample.reading = Arc::new(Reading {
                    zone: current.reading.zone.clone(),
                    signal: None,
                });
            }
        }
        Self::Current {
            sample,
            expired_signal,
        }
    }

    pub fn reading(&self) -> Option<&Arc<Reading>> {
        match self {
            Self::Current { sample, .. } => Some(&sample.reading),
            _ => None,
        }
    }

    pub fn on(&self) -> bool {
        self.reading().is_some_and(|r| r.zone.power == Power::On)
    }

    pub fn source_changed(&self, next: &Self) -> bool {
        match (self, next) {
            (Self::Current { sample: a, .. }, Self::Current { sample: b, .. }) => {
                let a = &a.reading.zone;
                let b = &b.reading.zone;
                a.power != b.power || (a.power == Power::On && a.input != b.input)
            }
            _ => std::mem::discriminant(self) != std::mem::discriminant(next),
        }
    }

    pub fn public(&self) -> Option<Json> {
        match self {
            Self::Missing => None,
            Self::Stale => Some(json!({ "stale": true })),
            Self::Unavailable => Some(json!({ "error": "Receiver unavailable. Power unknown." })),
            Self::Current {
                sample,
                expired_signal,
            } => {
                let mut report = public_reading(&sample.reading);
                report.set("model", sample.model.as_ref());
                if *expired_signal {
                    report.set("compression_limit", "Wait for a fresh signal");
                }
                Some(report)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use denon_client::{Signal, Zone};

    fn sample(input: &str, db: f64, diagnostics: bool) -> Reading {
        Reading {
            zone: Zone {
                power: Power::On,
                input: input.into(),
                db: Some(db),
                mode: "Stereo".into(),
                muted: Some(false),
            },
            signal: diagnostics.then(|| Signal {
                codec: "PCM".into(),
                ..Default::default()
            }),
        }
    }

    #[test]
    fn volume_polls_preserve_the_signal_clock_and_pending_commands() {
        let mut poll = ReceiverPoll::default();
        poll.reset("AVR");
        let mut current = Sample::default();
        assert_eq!(
            poll.publish(
                &mut current,
                Some(sample("BD", -40., true)),
                100,
                150,
                false,
                Some(1)
            ),
            2000
        );
        let source = current.source;
        let pending = current.receiver().unwrap().clone();
        assert!(
            matches!(current.recorded_receiver(), Some(Cow::Borrowed(r)) if r.signal.is_some())
        );

        poll.publish(
            &mut current,
            Some(sample("BD", -40., false)),
            1100,
            1150,
            true,
            Some(1),
        );
        assert!(Arc::ptr_eq(
            &pending.reading,
            &current.receiver().unwrap().reading
        ));
        assert_eq!(
            poll.publish(
                &mut current,
                Some(sample("BD", -41., false)),
                3000,
                3100,
                true,
                Some(1)
            ),
            250
        );
        assert_eq!(current.signal_at, 100);
        assert_eq!(current.source, source);
        assert_eq!(pending.reading.zone.db, Some(-40.));
        let changed = &current.receiver().unwrap().reading;
        assert_eq!(changed.zone.db, Some(-41.));
        assert_eq!(changed.signal.as_ref().unwrap().codec, "PCM");
        let recorded = current.recorded_receiver().unwrap();
        assert_eq!(recorded.zone.db, Some(-41.));
        assert!(recorded.signal.is_none());

        // A full poll refreshes even identical diagnostics.
        poll.publish(
            &mut current,
            Some(sample("BD", -41., true)),
            3250,
            3280,
            false,
            Some(1),
        );
        assert_eq!(current.signal_at, 3250);
        assert!(current.recorded_receiver().unwrap().signal.is_some());
        assert_eq!(
            poll.publish(
                &mut current,
                Some(sample("GAME", -41., false)),
                3600,
                3650,
                true,
                Some(1)
            ),
            250
        );
        assert_ne!(current.source, source);
        assert_eq!(current.signal_at, 0);
        assert!(current.receiver().unwrap().reading.signal.is_none());
    }

    #[test]
    fn a_fresh_connection_drops_diagnostics_even_on_the_same_input() {
        for next in [Some(2), None] {
            let mut poll = ReceiverPoll::default();
            let mut current = Sample::default();

            poll.publish(
                &mut current,
                Some(sample("BD", -40., true)),
                100,
                150,
                false,
                Some(1),
            );

            assert_eq!(
                poll.publish(
                    &mut current,
                    Some(sample("BD", -40., false)),
                    500,
                    600,
                    true,
                    next
                ),
                250
            );
            assert!(current.receiver().unwrap().reading.signal.is_none());
            assert_eq!(current.signal_at, 0);
        }
    }

    #[test]
    fn expired_diagnostics_cannot_authorize_a_command_or_replace_the_worker_sample() {
        let mut poll = ReceiverPoll::default();
        poll.reset("AVR");
        let mut current = Sample::default();
        poll.publish(
            &mut current,
            Some(sample("BD", -40., true)),
            50,
            80,
            false,
            Some(1),
        );
        let live = Displayed::Missing.next(Some(&current), true, true);
        let expired = live.next(Some(&current), true, false);
        let shown = expired.reading().unwrap();
        assert!(shown.signal.is_none());
        assert_eq!(
            expired.public().unwrap()["compression_limit"],
            "Wait for a fresh signal"
        );
        let still_expired = expired.next(Some(&current), true, false);
        assert!(Arc::ptr_eq(shown, still_expired.reading().unwrap()));
        let refreshed = still_expired.next(Some(&current), true, true);
        assert!(Arc::ptr_eq(
            live.reading().unwrap(),
            refreshed.reading().unwrap()
        ));
        assert!(live.reading().unwrap().signal.is_some());
        let stale = refreshed.next(Some(&current), false, true);
        assert!(stale.reading().is_none());
        assert_eq!(
            poll.publish(&mut current, None, 4000, 4050, false, Some(1)),
            4000
        );
        let down = stale.next(Some(&current), true, false);
        assert!(down.public().unwrap().contains("error"));
        assert!(down.reading().is_none());
        assert_eq!(current.signal_at, 0);
        poll.publish(
            &mut current,
            Some(sample("BD", -40., false)),
            8060,
            8100,
            true,
            Some(1),
        );
        assert!(current.receiver().unwrap().reading.signal.is_none());
    }
}
