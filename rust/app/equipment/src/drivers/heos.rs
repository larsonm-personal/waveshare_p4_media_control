//! Recording-only observer. No HEOS state, pending bytes or retry survives
//! a new owner, a new subscription or the original deadline.
use crate::{Check, Driver, Job, Response, Sample, Snapshot};
use media_transport::now;
use player_clients::heos::{Gap, Observer, Report};
use puck_policy::network::Backoff;
use puck_profiles::Subscription;
use std::sync::Arc;

#[derive(Default)]
pub struct Heos {
    host: Arc<str>,
    until: u64,
    delay: u32,
    retry: Backoff,
    client: Option<Observer>,
}

impl Heos {
    fn read(
        &mut self,
        cancelled: &impl Fn() -> bool,
    ) -> std::result::Result<Option<player_clients::heos::Progress>, Gap> {
        let client = match self.client.as_mut() {
            Some(client) => client,
            None => {
                let new = Observer::open(&self.host, cancelled).map_err(|_| Gap::Unavailable)?;
                self.client.insert(new)
            }
        };
        client.poll(cancelled)
    }

    fn report(&mut self, sample: &mut Sample, report: Report, at: u64) {
        if report.is_ok() {
            self.retry = Backoff::default();
        } else {
            self.client = None;
            self.delay = self.retry.schedule(at).saturating_sub(at) as u32;
        }
        // Keep the time of the actual change. A prolonged gap gets one
        // marker even if successive reconnect attempts fail differently.
        if let Snapshot::Heos(old) = &sample.snapshot
            && (*old == report || old.is_err() && report.is_err())
        {
            sample.heartbeat = true;
            return;
        }
        sample.snapshot = Snapshot::Heos(report);
        sample.sampled = at;
    }
}

impl Driver for Heos {
    fn reset(&mut self, subscription: &Subscription) {
        *self = Self::default();
        if let Subscription::Heos { host, until } = subscription {
            self.host = host.clone();
            self.until = *until;
        }
    }

    fn period(&self) -> u32 {
        self.delay
    }

    fn run(&mut self, _: &Job, sample: &mut Sample, check: &Check) -> Response {
        let until = self.until;
        let cancelled = || now() >= until || check.cancelled();
        if !cancelled() {
            let result = self.read(&cancelled);
            let at = now();
            if !cancelled() {
                self.delay = 100;
                match result {
                    Ok(Some(event)) => self.report(sample, Ok(event), at),
                    Err(error) => self.report(sample, Err(error), at),
                    Ok(None) => sample.heartbeat = true,
                }
                self.delay = u64::from(self.delay).min(until - at) as u32;
                return Response::default();
            }
        }
        self.client = None;
        self.delay = 0;
        Response::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use player_clients::heos::Progress;

    #[test]
    fn a_gap_is_recorded_once_and_a_fresh_report_resets_backoff() {
        let mut driver = Heos::default();
        let mut sample = Sample::default();
        driver.report(&mut sample, Err(Gap::DiscoveryTimeout), 70);
        for i in 1..12 {
            driver.report(&mut sample, Err(Gap::Unavailable), 70 + i * 10000);
            assert_eq!(sample.sampled, 70);
            assert!(sample.heartbeat);
            assert!((1000..=30000).contains(&driver.period()));
        }
        let fresh = Ok(Progress {
            state: "PAUSED",
            revision: 0,
            position: Some(7),
            duration: None,
            source: None,
            matched: true,
        });
        driver.report(&mut sample, fresh, 120000);
        driver.report(&mut sample, fresh, 130000);
        assert_eq!(sample.sampled, 120000);
        driver.report(&mut sample, Err(Gap::Unavailable), 140000);
        assert_eq!(driver.period(), 1000);
        driver.reset(&Subscription::Offline);
        assert_eq!(driver.period(), 0);
        assert!(driver.client.is_none());
    }
}
