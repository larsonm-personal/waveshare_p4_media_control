//! One authenticated setup window and one pending device operation.
//! The HTTPS task authenticates a browser and supplies an independent
//! owner ID. No credential, pairing code or address enters this state.
const WINDOW_MS: u64 = 5 * 60_000;
const OPERATION_MS: u64 = 120_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrowserId([u8; 16]);

impl BrowserId {
    /// Use a fresh, private identifier for each login. It has no wire format
    /// and cannot be presented as a credential.
    pub fn new(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub owner: BrowserId,
    pub id: u64,
    pub deadline: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Read,
    Local,
    Browser(Window),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    pub id: u64,
    pub deadline: u64,
}

#[derive(Clone, Copy, Debug)]
struct Pending {
    ticket: Ticket,
    configuration: u64,
    origin: Origin,
}

#[derive(Default)]
pub struct Review {
    serial: u64,
    window: Option<Window>,
    pending: Option<Pending>,
}

impl Review {
    fn issue(&mut self, deadline: u64) -> Option<Ticket> {
        self.serial = self.serial.checked_add(1)?;
        Some(Ticket {
            id: self.serial,
            deadline,
        })
    }
    pub fn window(&self) -> Option<Window> {
        self.window
    }
    pub fn window_for(&self, browser: BrowserId) -> Option<Window> {
        self.window.filter(|w| w.owner == browser)
    }
    pub fn permits(&self, now: u64, window: Window) -> bool {
        self.window == Some(window) && now < window.deadline
    }
    /// Only after successful reauthentication. Reopening setup retires
    /// pending work even if the same browser immediately signs in again.
    pub fn open(&mut self, now: u64, owner: BrowserId) -> Option<Window> {
        let ticket = self.issue(now.checked_add(WINDOW_MS)?)?;
        let next = Window {
            owner,
            id: ticket.id,
            deadline: ticket.deadline,
        };
        if let Some(old) = self.window {
            self.close(old);
        }
        self.window = Some(next);
        Some(next)
    }
    pub fn close(&mut self, window: Window) -> bool {
        if self.window != Some(window) {
            return false;
        }
        self.window = None;
        if self
            .pending
            .is_some_and(|p| p.origin == Origin::Browser(window))
        {
            self.pending = None;
        }
        true
    }
    pub fn begin(&mut self, now: u64, origin: Origin, configuration: u64) -> Option<Ticket> {
        if self.pending.is_some() || configuration == 0 {
            return None;
        }
        let mut deadline = now.checked_add(OPERATION_MS)?;
        if let Origin::Browser(window) = origin {
            if !self.permits(now, window) {
                return None;
            }
            deadline = deadline.min(window.deadline);
        }
        let ticket = self.issue(deadline)?;
        self.pending = Some(Pending {
            ticket,
            origin,
            configuration,
        });
        Some(ticket)
    }
    pub fn cancel(&mut self, id: u64) -> bool {
        if self.pending.is_some_and(|p| p.ticket.id == id) {
            self.pending = None;
            true
        } else {
            false
        }
    }
    /// A matched completion is consumed even if its base or owner changed.
    /// A delayed response from a different operation never consumes this one.
    pub fn finish(
        &mut self,
        now: u64,
        id: u64,
        origin: Origin,
        configuration: u64,
    ) -> Option<Ticket> {
        let pending = self.pending.filter(|p| p.ticket.id == id)?;
        self.pending = None;
        if now >= pending.ticket.deadline
            || configuration != pending.configuration
            || origin != pending.origin
        {
            return None;
        }
        if let Origin::Browser(owner) = origin
            && !self.permits(now, owner)
        {
            return None;
        }
        Some(pending.ticket)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Origin::*;
    const ONE: BrowserId = BrowserId([1; 16]);
    const TWO: BrowserId = BrowserId([2; 16]);

    #[test]
    fn setup_approval_is_bounded_by_both_deadlines() {
        let mut r = Review::default();
        assert!(r.window_for(ONE).is_none());
        let owner = r.open(10, ONE).unwrap();
        assert_eq!(owner.deadline, 300010);
        let origin = Browser(owner);
        let one = r.begin(110, origin, 1).unwrap();
        assert_eq!(one.deadline, 120110);
        assert_eq!(r.finish(120110, one.id, origin, 1), None);
        let two = r.begin(299999, origin, 1).unwrap();
        assert_eq!(two.deadline, owner.deadline);
        assert_eq!(r.finish(300010, two.id, origin, 1), None);
        assert_eq!(r.begin(300010, origin, 1), None);
        assert_eq!(r.open(u64::MAX, ONE), None);
    }
    #[test]
    fn never_commit_replaced_or_replayed_work() {
        let mut r = Review::default();
        let old = r.open(0, ONE).unwrap();
        let a = r.begin(1, Browser(old), 10).unwrap();
        assert!(r.begin(1, Local, 10).is_none());
        let current = r.open(2, ONE).unwrap();
        assert!(!r.close(old));
        let origin = Browser(current);
        let b = r.begin(3, origin, 10).unwrap();
        assert_ne!(a, b);
        assert_eq!(r.finish(4, a.id, Browser(old), 10), None);
        assert!(!r.cancel(a.id));
        assert_eq!(r.finish(5, b.id, origin, 10), Some(b));
        assert_eq!(r.finish(6, b.id, origin, 10), None);
        for (who, base) in [(origin, 11), (Local, 10), (Read, 10), (Browser(old), 10)] {
            let c = r.begin(7, origin, 10).unwrap();
            assert!(r.finish(8, c.id, who, base).is_none());
            assert!(r.finish(8, c.id, origin, 10).is_none());
        }
        let d = r.begin(9, origin, 11).unwrap();
        assert!(r.close(current));
        assert_eq!(r.finish(10, d.id, origin, 11), None);
    }
    #[test]
    fn a_pending_edit_cannot_use_someone_elses_window_or_a_new_grant() {
        let mut review = Review::default();
        let first = review.open(0, ONE).unwrap();
        assert_eq!(review.window_for(ONE), Some(first));
        assert_eq!(review.window_for(TWO), None);
        assert!(review.permits(1, first));
        let replacement = review.open(2, ONE).unwrap();
        assert!(!review.permits(2, first));
        assert!(review.begin(2, Browser(first), 1).is_none());
        let other = review.open(3, TWO).unwrap();
        assert!(!review.close(replacement));
        assert!(!review.permits(4, replacement));
        assert!(review.permits(other.deadline - 1, other));
        assert!(!review.permits(other.deadline, other));
        assert!(review.window_for(ONE).is_none());
        assert!(review.close(other));
        assert!(!review.permits(5, other));
    }

    #[test]
    fn independent_local_and_read_only_work() {
        for origin in [Local, Read] {
            let mut r = Review::default();
            let task = r.begin(1, origin, 4).unwrap();
            let browser = r.open(2, ONE).unwrap();
            assert!(r.close(browser));
            assert_eq!(r.finish(3, task.id, origin, 4), Some(task));
            let cancelled = r.begin(4, origin, 4).unwrap();
            assert!(r.cancel(cancelled.id));
            assert_eq!(r.finish(5, cancelled.id, origin, 4), None);
        }
    }
}
