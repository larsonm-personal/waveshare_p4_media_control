//! Per-role callback handoff. A stale callback cannot invalidate a later
//! connection even if Bluedroid has already reused the GATT handle.
use hid_input::media_keys::LinkId;
use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        atomic::{AtomicU16, Ordering::SeqCst},
    },
};

pub(crate) struct Inbox<T> {
    queue: Mutex<VecDeque<T>>,
    generation: AtomicU16,
    live: AtomicU16,
}

const LIMIT: usize = 8;

impl<T> Inbox<T> {
    pub(crate) const fn new() -> Self {
        Self {
            queue: Mutex::new(VecDeque::new()),
            generation: AtomicU16::new(0),
            live: AtomicU16::new(0),
        }
    }

    // Only the room starts and retires attempts. Reserve storage here so
    // the normal report path can enqueue without allocating or waiting.
    pub(crate) fn begin(&self) -> Option<LinkId> {
        self.end();
        let last = self.generation.load(SeqCst);
        let next = last.checked_add(1)?;
        self.generation
            .compare_exchange(last, next, SeqCst, SeqCst)
            .ok()?;
        self.queue.lock().unwrap().reserve(LIMIT);
        self.live.store(next, SeqCst);
        LinkId::new(next)
    }
    pub(crate) fn end(&self) {
        self.live.store(0, SeqCst);
        self.queue.lock().unwrap().clear();
    }
    pub(crate) fn current(&self, id: LinkId) -> bool {
        self.live.load(SeqCst) == id.get()
    }
    pub(crate) fn invalidate(&self, id: LinkId) {
        let _ = self.live.compare_exchange(id.get(), 0, SeqCst, SeqCst);
    }
    pub(crate) fn push(&self, id: LinkId, event: T) {
        if let Ok(mut q) = self.queue.try_lock()
            && q.len() < LIMIT
        {
            if self.current(id) {
                q.push_back(event)
            }
        } else {
            self.invalidate(id);
        }
    }
    pub(crate) fn update(&self, mut apply: impl FnMut(&mut T)) {
        for e in self.queue.lock().unwrap().iter_mut() {
            apply(e);
        }
    }
    pub(crate) fn pop(&self, id: LinkId) -> Result<Option<T>, ()> {
        let mut q = self.queue.lock().unwrap();
        if !self.current(id) {
            return Err(());
        }
        Ok(q.pop_front())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lost_release_retires_only_its_own_role_and_generation() {
        let input = Inbox::new();
        let other = Inbox::<u8>::new();
        let a = input.begin().unwrap();
        let b = other.begin().unwrap();
        for i in 0..=LIMIT {
            input.push(a, i);
        }
        assert_eq!(input.pop(a), Err(()));
        assert!(other.current(b));
        let next = input.begin().unwrap();
        input.invalidate(a);
        input.push(a, 45);
        input.push(next, 1);
        input.update(|x| *x = 0);
        assert_eq!(input.pop(next), Ok(Some(0)));
        assert_eq!(input.pop(next), Ok(None));
        let _busy = input.queue.lock().unwrap();
        input.push(next, 2);
        assert!(!input.current(next));
    }
    #[test]
    fn never_reissue_a_link_after_exhaustion() {
        let input = Inbox::<u8>::new();
        input.generation.store(u16::MAX - 1, SeqCst);
        let last = input.begin().unwrap();
        assert!(input.begin().is_none());
        assert!(!input.current(last));
    }
}
