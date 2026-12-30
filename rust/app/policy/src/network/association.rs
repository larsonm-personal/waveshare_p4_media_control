//! The room observes a single station. Driver events can wake it early.
//! A join request and an address lease have separate, bounded waits.
use super::{Backoff, Station};

const SAMPLE_MS: u64 = 2_000;
const JOIN_MS: u64 = 15_000;
const ADDRESS_MS: u64 = 20_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Connection {
    Offline,
    Online { station: Station, rssi: i32 },
}

/// All calls run on the owner's thread. A sample with an SSID but no usable
/// address indicates association while the address is still being obtained.
pub trait Radio {
    fn start(&mut self, network: &str) -> bool;
    fn sample(&mut self) -> Option<(Station, i32)>;
    fn connect(&mut self) -> bool;
    fn disconnect(&mut self);
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Disabled,
    Starting,
    Waiting,
    Joining,
    Address,
    Online,
}

#[derive(Default)]
pub struct Association {
    configured: String,
    phase: Phase,
    next_check: u64,
    deadline: u64,
    retry: Backoff,
}

impl Association {
    pub fn new(configured: String, started: bool) -> Self {
        let phase = if configured.is_empty() {
            Phase::Disabled
        } else if started {
            Phase::Waiting
        } else {
            Phase::Starting
        };
        Self {
            configured,
            phase,
            ..Self::default()
        }
    }
    pub fn configured(&self) -> &str {
        &self.configured
    }
    pub fn next_check(&self) -> u64 {
        self.next_check
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn disable(&mut self, driver: &mut impl Radio) {
        let active = matches!(self.phase, Phase::Online | Phase::Joining | Phase::Address);
        *self = Self::default();
        if active {
            driver.disconnect();
        }
    }
    fn retry(&mut self, now: u64) {
        self.phase = Phase::Waiting;
        self.next_check = self.retry.schedule(now);
    }
    fn wait(&mut self, now: u64, phase: Phase, limit: u64) {
        self.phase = phase;
        self.deadline = now.saturating_add(limit);
        self.next_check = now.saturating_add(SAMPLE_MS).min(self.deadline);
    }

    /// None leaves the current observation intact. A disconnect immediately
    /// retires the lease, even when the SDK still reports the old address.
    pub fn poll(&mut self, now: u64, lost: bool, driver: &mut impl Radio) -> Option<Connection> {
        use Phase::*;
        if self.phase == Disabled {
            return None;
        }
        let active = matches!(self.phase, Online | Joining | Address);
        if lost && active {
            self.retry(now);
            return Some(Connection::Offline);
        }
        // A later disconnect (including our own timeout cancellation)
        // cannot postpone or accelerate an existing retry.
        if now < self.next_check {
            return None;
        }
        if self.phase == Starting {
            if !driver.start(&self.configured) {
                self.next_check = self.retry.schedule(now);
                return Some(Connection::Offline);
            }
            self.phase = Waiting;
        }
        if !lost && let Some((station, rssi)) = driver.sample() {
            if station.lan(&self.configured).is_some() {
                self.phase = Online;
                self.retry = Backoff::default();
                self.next_check = now.saturating_add(SAMPLE_MS);
                return Some(Connection::Online { station, rssi });
            }
            if station.ssid != self.configured {
                driver.disconnect();
                self.retry(now);
                return Some(Connection::Offline);
            }
            if self.phase != Address {
                self.wait(now, Address, ADDRESS_MS);
                return Some(Connection::Offline);
            }
        }
        match self.phase {
            Waiting => {
                if driver.connect() {
                    self.wait(now, Joining, JOIN_MS);
                } else {
                    self.retry(now);
                }
            }
            Joining | Address if now < self.deadline => {
                self.next_check = now.saturating_add(SAMPLE_MS).min(self.deadline);
            }
            Joining | Address => {
                driver.disconnect();
                self.retry(now);
            }
            Online => self.retry(now),
            Disabled | Starting => unreachable!(),
        }
        Some(Connection::Offline)
    }
}
