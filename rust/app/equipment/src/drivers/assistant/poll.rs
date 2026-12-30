//! Independent entity failures do not suspend a healthy account. Account
//! cooldowns cover reads, guards and services, including manual refreshes.
use assistant_client::RequestIssue;

const INTERVAL: u64 = 2500;
const RETRY: u64 = 8000;

#[derive(Default)]
pub(super) struct Poll {
    pub cursor: usize,
    pub parked: Option<&'static str>,
    pub pause: Option<&'static str>,
    resume: u64,
    wake: Option<u64>,
    retry: Vec<u64>,
    transient: bool,
}

impl Poll {
    pub fn init(&mut self, count: usize, at: u64) {
        *self = Self {
            retry: vec![0; count],
            wake: Some(at),
            ..Self::default()
        };
    }

    pub fn delay(&self, at: u64) -> u32 {
        self.wake.map_or(0, |t| t.saturating_sub(at).max(1) as u32)
    }

    pub fn allowed(&mut self, at: u64, manual: bool) -> bool {
        if at < self.resume {
            return false;
        }
        if manual {
            self.parked = None;
            self.retry.fill(0);
        }
        if self.parked.is_some() {
            return false;
        }
        self.pause = None;
        self.transient = false;
        true
    }

    pub fn resume_at(&mut self, slot: usize, at: u64) {
        self.cursor = slot;
        self.wake = Some(at);
    }

    pub fn due(&self, slot: usize, at: u64) -> bool {
        at >= self.retry[slot]
    }

    pub fn finish(&mut self, at: u64) {
        // Do not insert an extra pass between normal polls just to retry
        // a failed slot. Pick it up on the first regular pass after RETRY.
        self.wake = Some(at + INTERVAL);
    }

    pub fn notice(&self) -> Option<&'static str> {
        self.pause.or_else(|| {
            self.retry
                .iter()
                .any(|&t| t != 0)
                .then_some("Check unavailable switches. Other readings continue.")
        })
    }

    fn park(&mut self, message: &'static str) {
        self.parked = Some(message);
        self.wake = None;
    }

    fn cool_down(&mut self, at: u64, message: &'static str) {
        self.pause = Some(message);
        self.resume = at + RETRY;
        self.wake = Some(self.resume);
    }

    /// A service refusal can suspend all requests, even when returned
    /// to a button press or scene instead of a background read. An
    /// ambiguous transport failure still permits a separate readback.
    pub fn suspend_account(&mut self, at: u64, issue: RequestIssue) -> bool {
        match issue {
            RequestIssue::Access => {
                self.park("Access refused. Restore access and tap Refresh, or replace the token.")
            }
            RequestIssue::Setup => {
                self.park("Check the Home Assistant address and authorization, then tap Refresh.")
            }
            RequestIssue::Certificate => {
                self.cool_down(at, "Check the certificate and clock. Retrying securely.")
            }
            RequestIssue::RateLimit => {
                self.cool_down(at, "Home Assistant rate limit. Retrying in 8 seconds.")
            }
            RequestIssue::Transport | RequestIssue::Missing | RequestIssue::Transient => {
                return false;
            }
        }
        true
    }

    /// Return whether the pass may advance to another entity. At most one
    /// additional read distinguishes a single 5xx from a general outage.
    pub fn observe(&mut self, slot: usize, at: u64, issue: Option<RequestIssue>) -> bool {
        let Some(issue) = issue else {
            self.retry[slot] = 0;
            self.transient = false;
            return true;
        };
        self.cursor = (slot + 1) % self.retry.len();
        if self.suspend_account(at, issue) {
            return false;
        }
        if issue == RequestIssue::Transport {
            self.cool_down(at, "Home Assistant unreachable. Retrying in 8 seconds.");
            return false;
        }
        self.retry[slot] = at + RETRY;
        if self.transient && issue == RequestIssue::Transient {
            self.cool_down(
                at,
                "Home Assistant is returning errors. Retrying in 8 seconds.",
            );
            return false;
        }
        self.transient = issue == RequestIssue::Transient;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_bad_slot_leaves_all_healthy_slots_on_the_normal_clock() {
        for slot in 0..3 {
            for issue in [RequestIssue::Missing, RequestIssue::Transient] {
                let mut p = Poll::default();
                p.init(3, 0);
                let mut counts = [0; 3];
                for at in (0..=10000).step_by(2500) {
                    assert!(p.allowed(at, false));
                    let start = p.cursor;
                    for offset in 0..3 {
                        let i = (start + offset) % 3;
                        if p.due(i, at) {
                            counts[i] += 1;
                            assert!(p.observe(i, at, (i == slot).then_some(issue)));
                        }
                    }
                    p.finish(at);
                    assert_eq!(p.delay(at), 2500);
                    assert!(p.notice().is_some());
                }
                assert_eq!(counts[slot], 2);
                counts[slot] = 5;
                assert_eq!(counts, [5; 3]);
            }
        }
    }

    #[test]
    fn cooldown_also_applies_to_services_without_any_switches() {
        let mut p = Poll::default();
        for issue in [RequestIssue::RateLimit, RequestIssue::Certificate] {
            p.init(0, 0);
            assert!(p.suspend_account(123, issue));
            assert!(!p.allowed(123 + RETRY - 1, true));
            assert!(p.allowed(123 + RETRY, false));
            assert!(p.notice().is_none());
        }
        assert!(!p.suspend_account(10000, RequestIssue::Transport));
        assert!(p.allowed(10001, false));
        assert!(p.suspend_account(11000, RequestIssue::Access));
        assert!(!p.allowed(90000, false));
        assert!(p.allowed(90000, true));
    }

    #[test]
    fn endpoint_failures_rotate_the_next_probe_and_rate_limits_cover_refresh() {
        let mut p = Poll::default();
        p.init(5, 0);
        for issue in [
            RequestIssue::RateLimit,
            RequestIssue::Transport,
            RequestIssue::Certificate,
        ] {
            p.init(5, 0);
            for slot in 0..5 {
                let at = slot as u64 * RETRY;
                assert!(p.allowed(at, false));
                assert_eq!(p.cursor, slot);
                assert!(!p.observe(slot, at, Some(issue)));
                assert!(!p.allowed(at + RETRY - 1, true));
                assert_eq!(p.delay(at), RETRY as u32);
            }
        }
        p.init(5, 0);
        assert!(p.observe(0, 1, Some(RequestIssue::Transient)));
        assert!(!p.observe(1, 2, Some(RequestIssue::Transient)));
        assert_eq!(p.cursor, 2);
        assert_eq!(p.delay(2), 8000);
    }

    #[test]
    fn only_an_explicit_read_resumes_after_access_refusal() {
        let mut p = Poll::default();
        p.init(2, 1);
        assert!(!p.observe(0, 1, Some(RequestIssue::Access)));
        assert_eq!(p.delay(100), 0);
        assert!(!p.allowed(600000, false));
        assert!(p.allowed(600001, true));
        assert!(p.observe(1, 600002, None));
        p.finish(600002);
        assert!(p.notice().is_none());
        assert_eq!(p.delay(600002), 2500);
        p.init(1, 1);
        assert_eq!(p.cursor, 0);
    }
}
