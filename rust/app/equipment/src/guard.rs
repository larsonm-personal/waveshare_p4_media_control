//! A power command can wait for a receiver read or TV socket. Keep the
//! original expiry and revoke the command as soon as any required outlet
//! stops reporting off, even partway through a multi-switch HA poll.
use crate::{AssistantSample, Job, Pin, Sample, Snapshot};
use puck_policy::{
    assistant::Observation,
    scene::{MAX_AGE, Power},
    switches::Target,
};
use std::collections::BTreeMap;
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Default)]
pub struct PowerGuard(Option<Box<Required>>);

#[derive(Clone, Default)]
struct Required {
    outlets: Vec<(u8, Arc<AtomicBool>)>,
    stopped: OnceLock<u8>,
}

impl PowerGuard {
    // Remember which check actually vetoed dispatch. Another outlet can
    // change during the follow-up receiver poll before the room gets
    // the result. Do not guess the cause from a later room snapshot.
    pub(crate) fn current(&self) -> bool {
        let Some(check) = &self.0 else { return true };
        for (slot, off) in &check.outlets {
            if !off.load(Ordering::Acquire) {
                check.stopped.get_or_init(|| *slot);
                return false;
            }
        }
        check.stopped.get().is_none()
    }
    pub fn stopped_by(&self) -> Option<u8> {
        self.0.as_ref()?.stopped.get().copied()
    }
}

#[derive(Clone, Default)]
pub(crate) struct OffReadings(BTreeMap<u32, Arc<AtomicBool>>);

impl OffReadings {
    pub(crate) fn revoke(&mut self, slot: u32) {
        if let Some(off) = self.0.remove(&slot) {
            off.store(false, Ordering::Release);
        }
    }

    pub(crate) fn clear(&mut self) {
        for off in self.0.values() {
            off.store(false, Ordering::Release);
        }
        self.0.clear();
    }
}

impl AssistantSample {
    pub(crate) fn record(&mut self, item: Observation) {
        if item.power == Power::Off {
            // Do not replace a continuous off interval on a normal poll.
            self.off
                .0
                .entry(item.slot)
                .or_insert_with(|| Arc::new(AtomicBool::new(true)));
        } else {
            self.off.revoke(item.slot);
        }
        match self.switches.binary_search_by_key(&item.slot, |s| s.slot) {
            Ok(i) => self.switches[i] = item,
            Err(i) => self.switches.insert(i, item),
        }
    }
}

impl Job {
    /// Bind the HA connection as well as the individual off intervals.
    /// A later off reading must never rearm an older revoked command.
    pub fn protect_power(&mut self, sample: &Sample, connection: Pin, guards: &[Target]) -> bool {
        let Snapshot::Assistant(ha) = &sample.snapshot else {
            return false;
        };
        if !connection.bound() || ha.paused || self.expires <= self.issued {
            return false;
        }
        let check = self.sources.power.0.insert(Box::new(Required {
            outlets: Vec::with_capacity(guards.len()),
            ..Default::default()
        }));
        for target in guards {
            let Ok(slot) = u8::try_from(target.slot) else {
                return false;
            };
            let key = u32::from(slot);
            let item = ha
                .switches
                .binary_search_by_key(&key, |s| s.slot)
                .ok()
                .map(|i| ha.switches[i])
                .filter(|s| s.current(u64::from(connection.seen), self.issued) == Power::Off);
            let (Some(item), Some(valid)) = (item, ha.off.0.get(&key)) else {
                check.stopped.get_or_init(|| slot);
                return false;
            };
            check.outlets.push((slot, valid.clone()));
            self.expires = self.expires.min(item.started.saturating_add(MAX_AGE));
        }
        self.sources.assistant = connection;
        self.sources.current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    fn point(slot: u32, power: Power, at: u64) -> Observation {
        Observation {
            slot,
            power,
            source: 3,
            started: at,
            received: at + 1,
        }
    }

    fn ready() -> Sample {
        let mut sample = Sample::default();
        let ha = sample.assistant_mut();
        for slot in [0, 2, 3] {
            ha.record(point(slot, Power::Off, 100 + u64::from(slot)));
        }
        sample
    }

    fn try_send(sample: &Sample, link: &Arc<AtomicU32>, at: u64) -> Option<Job> {
        let mut job = Job {
            issued: at,
            expires: at + 2000,
            ..Job::default()
        };
        let targets = [0, 2].map(|slot| Target {
            slot,
            required: true,
            ..Target::default()
        });
        job.protect_power(sample, Pin::latest(link), &targets)
            .then_some(job)
    }

    #[test]
    fn old_snapshot_cannot_revive_a_revoked_command() {
        let link = Arc::new(AtomicU32::new(3));
        for problem in [Power::On, Power::Unknown] {
            for slot in [0, 2] {
                let mut worker = ready();
                let queued = worker.clone();
                let job = try_send(&queued, &link, 200).unwrap();
                let ha = worker.assistant_mut();
                ha.record(point(3, Power::On, 220));
                ha.record(point(slot, Power::Off, 230));
                assert!(job.sources.current());
                ha.record(point(slot, problem, 240));
                assert!(!job.sources.current());
                ha.record(point(slot, Power::Off, 250));
                assert!(!job.sources.current());
                assert!(try_send(&queued, &link, 260).is_none());
                assert!(try_send(&worker, &link, 260).is_some());
            }
        }
    }

    #[test]
    fn report_the_veto_even_if_another_outlet_changes_afterwards() {
        let mut worker = ready();
        let link = Arc::new(AtomicU32::new(3));
        let job = try_send(&worker, &link, 200).unwrap();
        assert_eq!(job.sources.power.stopped_by(), None);
        worker.assistant_mut().record(point(2, Power::Unknown, 201));
        assert!(!job.sources.current());
        worker.assistant_mut().record(point(0, Power::On, 202));
        assert!(!job.sources.current());
        assert_eq!(job.sources.power.stopped_by(), Some(2));
    }

    #[test]
    fn a_refresh_cannot_extend_the_original_power_window() {
        let link = Arc::new(AtomicU32::new(3));
        let mut worker = ready();
        let deadline = 100 + MAX_AGE;
        let job = try_send(&worker, &link, deadline - 1).unwrap();
        assert!(!job.expired(deadline - 1));
        assert!(try_send(&worker, &link, deadline).is_none());
        worker
            .assistant_mut()
            .record(point(0, Power::Off, deadline - 2));
        assert!(job.expired(deadline));
        let fresh = try_send(&worker, &link, deadline).unwrap();
        assert_eq!(fresh.expires, deadline + 2);
        link.fetch_add(1, Ordering::AcqRel);
        assert!(!fresh.sources.current());
        assert!(try_send(&worker, &link, deadline).is_none());
    }

    #[test]
    fn service_pause_and_missing_outlets_fail_closed() {
        let link = Arc::new(AtomicU32::new(3));
        let mut worker = ready();
        let job = try_send(&worker, &link, 200).unwrap();
        worker.assistant_mut().off.clear();
        assert!(!job.sources.current());
        assert!(try_send(&worker, &link, 201).is_none());
        worker.assistant_mut().record(point(2, Power::Off, 202));
        assert!(try_send(&worker, &link, 204).is_none());
        worker.assistant_mut().record(point(0, Power::Off, 206));
        assert!(try_send(&worker, &link, 208).is_some());
        worker.assistant_mut().paused = true;
        assert!(try_send(&worker, &link, 210).is_none());
        assert!(try_send(&Sample::default(), &link, 211).is_none());
    }
}
