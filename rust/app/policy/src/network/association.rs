//! Decide when to observe the station or start another join. The caller
//! provides a monotonic millisecond clock and the latched disconnect event.
//! See NET-01 for the open long-outage and missing-event cases.
use super::Station;

const CHECK_MS: u64 = 2000;
const AFTER_LOSS_MS: u64 = 1000;
const AFTER_ERROR_MS: u64 = 3000;
const ATTEMPTS: u8 = 5;

/// A poll can return no observation when the radio is inactive or the next
/// sample is not due. An explicit Offline observation retires the old lease.
#[derive(Debug, PartialEq, Eq)]
pub enum Connection {
    Offline,
    Online { station: Station, rssi: i32 },
}

#[derive(Default)]
struct Attempts {
    count: u8,
    retry: Option<u64>,
}

#[derive(Default)]
pub struct Association {
    configured: String,
    next_check: u64,
    attempts: Option<Attempts>,
}

impl Association {
    /// Keep the configured SSID for the setup screen even if the driver
    /// could not start. A disabled radio cannot initiate a connection.
    pub fn new(configured: String, started: bool) -> Self {
        Self {
            attempts: (started && !configured.is_empty()).then(Attempts::default),
            configured,
            next_check: 0,
        }
    }
    pub fn configured(&self) -> &str {
        &self.configured
    }
    pub fn next_check(&self) -> u64 {
        self.next_check
    }

    /// A successful call to connect means the driver accepted the request.
    /// Only a valid lease clears the accumulated attempts.
    pub fn poll(
        &mut self,
        now: u64,
        lost: bool,
        observe: impl FnOnce() -> Option<(Station, i32)>,
        connect: impl FnOnce() -> bool,
    ) -> Option<Connection> {
        if now < self.next_check && (!lost || self.attempts.is_none()) {
            return None;
        }
        self.next_check = now.saturating_add(CHECK_MS);
        let attempts = self.attempts.as_mut()?;
        if lost {
            attempts
                .retry
                .get_or_insert(now.saturating_add(AFTER_LOSS_MS));
        } else if let Some((station, rssi)) = observe()
            && station.lan(&self.configured).is_some()
        {
            *attempts = Attempts::default();
            return Some(Connection::Online { station, rssi });
        }
        if attempts.retry.is_some_and(|deadline| now >= deadline) {
            attempts.retry = None;
            if attempts.count < ATTEMPTS {
                attempts.count += 1;
                if !connect() {
                    attempts.retry = Some(now.saturating_add(AFTER_ERROR_MS));
                }
            }
        }
        Some(Connection::Offline)
    }
}
