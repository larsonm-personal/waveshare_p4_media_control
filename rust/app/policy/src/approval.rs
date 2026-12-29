//! One authenticated setup window and one pending device operation.
//! A window number is a private generation, not a bearer credential.
//! Native code authenticates the caller and identifies the device. Neither
//! a cookie, a pairing code nor a private address enters this state.
const WINDOW_MS: u64 = 5 * 60_000;
const OPERATION_MS: u64 = 120_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Read,
    Local,
    Browser(u64),
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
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
    window: Ticket,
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
    /// Only after successful native reauthentication. A new owner cannot
    /// inherit a job even if the same browser immediately signs in again.
    pub fn open(&mut self, now: u64) -> Option<Ticket> {
        let next = self.issue(now.checked_add(WINDOW_MS)?)?;
        self.close(self.window.id);
        self.window = next;
        Some(next)
    }
    pub fn close(&mut self, owner: u64) -> bool {
        if owner == 0 || owner != self.window.id {
            return false;
        }
        self.window = Ticket::default();
        if self
            .pending
            .is_some_and(|p| p.origin == Origin::Browser(owner))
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
        if let Origin::Browser(id) = origin {
            if id == 0 || id != self.window.id || now >= self.window.deadline {
                return None;
            }
            deadline = deadline.min(self.window.deadline);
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
            && (owner != self.window.id || now >= self.window.deadline)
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

    #[test]
    fn setup_approval_is_bounded_by_both_deadlines() {
        let mut r = Review::default();
        assert_eq!(r.begin(20, Browser(0), 1), None);
        let owner = r.open(10).unwrap();
        assert_eq!(owner.deadline, 300010);
        let origin = Browser(owner.id);
        let one = r.begin(110, origin, 1).unwrap();
        assert_eq!(one.deadline, 120110);
        assert_eq!(r.finish(120110, one.id, origin, 1), None);
        let two = r.begin(299999, origin, 1).unwrap();
        assert_eq!(two.deadline, owner.deadline);
        assert_eq!(r.finish(300010, two.id, origin, 1), None);
        assert_eq!(r.begin(300010, origin, 1), None);
        assert_eq!(r.open(u64::MAX), None);
    }
    #[test]
    fn never_commit_replaced_or_replayed_work() {
        let mut r = Review::default();
        let old = r.open(0).unwrap();
        let a = r.begin(1, Browser(old.id), 10).unwrap();
        assert!(r.begin(1, Local, 10).is_none());
        let current = r.open(2).unwrap();
        assert!(!r.close(old.id));
        let origin = Browser(current.id);
        let b = r.begin(3, origin, 10).unwrap();
        assert_ne!(a, b);
        assert_eq!(r.finish(4, a.id, Browser(old.id), 10), None);
        assert!(!r.cancel(a.id));
        assert_eq!(r.finish(5, b.id, origin, 10), Some(b));
        assert_eq!(r.finish(6, b.id, origin, 10), None);
        for (who, base) in [(origin, 11), (Local, 10), (Read, 10), (Browser(old.id), 10)] {
            let c = r.begin(7, origin, 10).unwrap();
            assert!(r.finish(8, c.id, who, base).is_none());
            assert!(r.finish(8, c.id, origin, 10).is_none());
        }
        let d = r.begin(9, origin, 11).unwrap();
        assert!(r.close(current.id));
        assert_eq!(r.finish(10, d.id, origin, 11), None);
    }
    #[test]
    fn independent_local_and_read_only_work() {
        for origin in [Local, Read] {
            let mut r = Review::default();
            let task = r.begin(1, origin, 4).unwrap();
            let browser = r.open(2).unwrap();
            assert!(r.close(browser.id));
            assert_eq!(r.finish(3, task.id, origin, 4), Some(task));
            let cancelled = r.begin(4, origin, 4).unwrap();
            assert!(r.cancel(cancelled.id));
            assert_eq!(r.finish(5, cancelled.id, origin, 4), None);
        }
    }
}
