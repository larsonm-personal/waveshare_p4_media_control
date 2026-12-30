//! Login cooldown and the one-use local approval window.
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, Zeroizing};

pub struct LoginLimit {
    next: u64,
    delay: u64,
}
impl Default for LoginLimit {
    fn default() -> Self {
        Self { next: 0, delay: 1 }
    }
}
impl LoginLimit {
    pub fn retry_after(&self, now: u64) -> u32 {
        self.next.saturating_sub(now).div_ceil(1000) as u32
    }
    pub fn record(&mut self, now: u64, accepted: bool) {
        if accepted {
            self.delay = 1;
        }
        self.next = now.saturating_add(self.delay * 1000);
        if !accepted {
            self.delay = (self.delay * 2).min(10);
        }
    }
}
pub(super) fn same(a: &str, b: &str) -> bool {
    bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

#[derive(Default)]
pub struct Window {
    deadline: u64,
    session: Zeroizing<String>,
    permission: Zeroizing<String>,
}
impl Window {
    pub const SECONDS: u32 = 3600;
    pub fn open(&mut self, now: u64) {
        self.close();
        self.deadline = now.saturating_add(u64::from(Self::SECONDS) * 1000);
    }
    pub fn close(&mut self) {
        *self = Self::default();
    }
    pub fn remaining(&self, now: u64) -> u32 {
        self.deadline.saturating_sub(now).div_ceil(1000) as u32
    }
    pub fn can_sign_in(&self, now: u64) -> bool {
        self.remaining(now) > 0 && self.session.is_empty()
    }
    pub fn sign_in(&mut self, now: u64, key: &str, grant: &str) -> bool {
        if !self.can_sign_in(now) || key.is_empty() || grant.is_empty() || key == grant {
            return false;
        }
        self.session.push_str(key);
        self.permission.push_str(grant);
        true
    }
    pub fn authenticated(&self, now: u64, key: &str) -> bool {
        self.remaining(now) > 0 && !self.session.is_empty() && same(&self.session, key)
    }
    pub fn permits(&self, now: u64, key: &str, grant: &str) -> bool {
        self.authenticated(now, key) && !self.permission.is_empty() && same(&self.permission, grant)
    }
    pub fn claim(&mut self, now: u64, key: &str, grant: &str) -> bool {
        if !self.permits(now, key, grant) {
            return false;
        }
        self.permission.zeroize();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_cooldown() {
        let mut limit = LoginLimit::default();
        let mut t = 500;
        for wait in [1, 2, 4, 8, 10, 10] {
            assert_eq!(limit.retry_after(t), 0);
            limit.record(t, false);
            assert_eq!(limit.retry_after(t), wait);
            t += u64::from(wait) * 1000;
            assert_eq!(limit.retry_after(t - 1), 1);
        }
        limit.record(t, true);
        assert_eq!(limit.retry_after(t + 999), 1);
        assert_eq!(limit.retry_after(t + 1000), 0);
        limit.record(t + 1000, false);
        assert_eq!(limit.retry_after(t + 1000), 1);
    }
    #[test]
    fn one_claim_per_window() {
        let mut w = Window::default();
        let start = 1234;
        let end = start + 3600000;
        assert!(!w.sign_in(start, "one", "a"));
        w.open(start);
        assert_eq!(w.remaining(start), 3600);
        assert_eq!(w.remaining(end - 1), 1);
        assert!(w.sign_in(end - 1, "one", "a") && !w.sign_in(end, "three", "c"));
        assert!(!w.claim(end, "one", "a") && !w.authenticated(end, "one"));
        w.open(end);
        assert!(w.sign_in(end, "two", "b") && !w.sign_in(end, "three", "c"));
        assert!(!w.claim(end, "one", "a") && !w.claim(end, "two", "a"));
        assert!(w.permits(end, "two", "b") && !w.permits(end, "two", "a"));
        assert!(w.claim(end, "two", "b"));
        assert!(
            !w.claim(end, "two", "b") && !w.permits(end, "two", "b") && w.authenticated(end, "two")
        );
        w.close();
        assert!(!w.authenticated(end, "two"));
    }
}
