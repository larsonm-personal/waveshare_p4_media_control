//! A zone report and its signal details can expire at different times.
//! Polling decisions use the beginning of a read for freshness.
use super::EXPIRY;
use avr_control::owned::{Reading, Zone};
use std::borrow::Cow;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    #[default]
    Unavailable,
    Expired,
    Zone,
    Signal,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    #[default]
    Zone,
    Refresh,
    Details,
}
#[derive(Default, Clone, Debug)]
pub struct Poll {
    latest: Option<Reading>,
    next: Next,
    reason: Option<String>,
    due: u64,
    zone_at: u64,
    signal_at: u64,
    input_since: u64,
}
impl Poll {
    pub fn refresh(&mut self) {
        self.next = Next::Refresh;
    }
    pub fn due(&self, t: u64) -> bool {
        self.next != Next::Zone || t >= self.due
    }
    pub fn details(&self) -> Option<&Zone> {
        if self.next == Next::Details {
            Some(&self.latest.as_ref()?.zone)
        } else {
            None
        }
    }
    pub fn record(&mut self, mut result: Reading, start: u64, now: u64, poll_details: bool) {
        if start > now || now - start >= EXPIRY {
            self.failed("Reading expired", now);
            return;
        }
        let previous = self.current(now);
        let same = self.next == Next::Zone && previous.is_some_and(|z| z.same_source(&result.zone));
        if previous.is_none_or(|z| z.power != result.zone.power || z.input != result.zone.input) {
            self.input_since = now;
        }
        let details = self.next == Next::Details;
        self.next = Next::Zone;
        if !details {
            self.due = now + 2000;
        }
        if details || !poll_details {
            self.signal_at = start;
        } else {
            let age = now.saturating_sub(self.signal_at);
            if same && age < EXPIRY {
                result.signal = self.latest.take().and_then(|r| r.signal);
            }
            if result.zone.view().can_read_signal() && (!same || age >= 4000) {
                self.next = Next::Details;
            }
        }
        self.zone_at = start;
        self.latest = Some(result);
    }
    pub fn failed(&mut self, reason: &str, now: u64) {
        self.latest = None;
        self.reason = Some(reason.into());
        self.next = Next::Zone;
        self.due = now + 5000;
    }
    pub fn zone_started(&self) -> u64 {
        self.zone_at
    }
    pub fn input_since(&self) -> u64 {
        self.input_since
    }
    pub fn current(&self, t: u64) -> Option<&Zone> {
        let r = self.latest.as_ref()?;
        (t.saturating_sub(self.zone_at) < EXPIRY).then_some(&r.zone)
    }
    pub fn status(&self, t: u64) -> Status {
        let Some(r) = &self.latest else {
            return Status::Unavailable;
        };
        if self.current(t).is_none() {
            Status::Expired
        } else if r.signal.is_some() && t.saturating_sub(self.signal_at) < EXPIRY {
            Status::Signal
        } else {
            Status::Zone
        }
    }
    /// Borrow the latest sample unless its signal expires before its zone.
    pub fn reading(&self, t: u64) -> Option<Cow<'_, Reading>> {
        let sample = self.latest.as_ref()?;
        match self.status(t) {
            Status::Unavailable | Status::Expired => None,
            Status::Zone if sample.signal.is_some() => Some(Cow::Owned(Reading {
                zone: sample.zone.clone(),
                signal: None,
            })),
            Status::Zone | Status::Signal => Some(Cow::Borrowed(sample)),
        }
    }
    pub fn unavailable(&self, t: u64) -> &str {
        if self.status(t) == Status::Expired {
            "Reading expired"
        } else {
            self.reason.as_deref().unwrap_or("Connecting")
        }
    }
}
