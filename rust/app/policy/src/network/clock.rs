//! The SDK manages synchronization after a successful start. A transient
//! startup error must not leave HTTPS waiting for the next Wi-Fi outage.
use super::Backoff;

/// One lease. The room calls poll on its ordinary station sampling cadence.
#[derive(Default)]
pub struct ClockStart {
    started: bool,
    next_attempt: u64,
    retry: Backoff,
}

impl ClockStart {
    pub fn poll(&mut self, now: u64, start: impl FnOnce() -> bool) {
        if !self.started && now >= self.next_attempt {
            self.started = start();
            if !self.started {
                self.next_attempt = self.retry.schedule(now);
            }
        }
    }

    pub fn retrying(&self) -> bool {
        !self.started && self.next_attempt != 0
    }
}

/// A freshly booted board can report uptime as seconds since 1970 until
/// the first time reply. Suppress impossible dates in Webmin, including
/// samples before the start of the device certificate's 2026 validity.
/// This display check does not authenticate the clock or authorize TLS.
pub fn observed_seconds(seconds: u64, age_ms: u64) -> u64 {
    let sample = seconds.saturating_sub(age_ms / 1000);
    if sample >= 1_767_225_600 { sample } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_start_failure_retries_without_reassociation() {
        let mut clock = ClockStart::default();
        for t in [0, 1000, 2000, 3000, 5000, 9000, 17000, 33000] {
            clock.poll(t, || false);
            assert!(clock.retrying());
            clock.poll(t + 999, || panic!("retry too soon"));
        }
        clock.poll(62_999, || panic!("persistent failure must back off"));
        clock.poll(63_000, || true);
        assert!(!clock.retrying());
        clock.poll(600_000, || panic!("SDK already owns synchronization"));
    }

    #[test]
    fn uptime_is_never_shown_as_local_time() {
        assert_eq!(observed_seconds(124, 0), 0);
        assert_eq!(observed_seconds(3, 10_000), 0);
        assert_eq!(observed_seconds(1_767_225_600, 1000), 0);
        assert_eq!(observed_seconds(1_767_225_601, 1999), 1_767_225_600);
    }
}
