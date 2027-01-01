//! One synchronous request at a time from an HTTP handler to its controller.
//! The listener and the queue belong to the same network lease.
use crate::{Answer, Problem};
use std::sync::{
    Arc, Condvar, Mutex,
    mpsc::{self, Receiver, SyncSender},
};

type Call<C> = Box<dyn FnOnce(&mut C) + Send>;

/// Only the controller thread runs requests. It can own non-Send resources.
pub struct Inbox<C, Server> {
    // Rust drops fields in declaration order. Closing the receiver first
    // releases a handler waiting on a reply before the server joins it.
    requests: Receiver<Call<C>>,
    _server: Server,
}

/// Hand this end to the HTTP handler when the listener starts.
pub struct Client<C>(SyncSender<Call<C>>);

impl<C, Server> Inbox<C, Server> {
    pub fn open<E>(start: impl FnOnce(Client<C>) -> Result<Server, E>) -> Result<Self, E> {
        let (sender, requests) = mpsc::sync_channel(1);
        let server = start(Client(sender))?;
        Ok(Self {
            requests,
            _server: server,
        })
    }

    /// Run at most one ready request, without blocking for the next one.
    pub fn process(&self, controller: &mut C) -> bool {
        let Ok(call) = self.requests.try_recv() else {
            return false;
        };
        call(controller);
        true
    }
}

// ESP-IDF starts and deletes a new HTTP task on each lease. A blocking
// std channel receive parks the calling thread and keeps a thread-local
// wait context. The HTTP task is not a Rust thread. Keep the wait state
// with this one request instead, including on listener shutdown.
struct Slot<T> {
    result: Mutex<Option<Answer<T>>>,
    ready: Condvar,
}

struct Reply<T> {
    slot: Arc<Slot<T>>,
    result: Option<Answer<T>>,
}
impl<T> Reply<T> {
    fn finish(mut self, result: Answer<T>) {
        self.result = Some(result);
    }
}
impl<T> Drop for Reply<T> {
    fn drop(&mut self) {
        // A queued call discarded with its lease still owns the only reply.
        let result = self
            .result
            .take()
            .unwrap_or_else(|| Err(Problem::new("Webmin closed.", 503)));
        *self.slot.result.lock().unwrap() = Some(result);
        self.slot.ready.notify_one();
    }
}

impl<C> Client<C> {
    /// Wake the controller only after a successful enqueue. Only owned
    /// results may leave the controller. Never retry a dropped operation.
    pub fn call<T: Send + 'static>(
        &self,
        wake: impl FnOnce(),
        work: impl FnOnce(&mut C) -> Answer<T> + Send + 'static,
    ) -> Answer<T> {
        let slot = Arc::new(Slot {
            result: Mutex::new(None),
            ready: Condvar::new(),
        });
        let reply = Reply {
            slot: Arc::clone(&slot),
            result: None,
        };
        self.0
            .try_send(Box::new(move |controller| reply.finish(work(controller))))
            .map_err(|_| Problem::new("Webmin unavailable. Check network settings.", 503))?;
        wake();
        let result = slot.result.lock().unwrap();
        let mut received = slot
            .ready
            .wait_while(result, |value| value.is_none())
            .unwrap();
        received.take().unwrap()
    }
}

/// Owns one listener or one pending start for the current lease. Dropping
/// it cancels a retry and releases any outstanding request before shutdown.
#[derive(Default)]
pub enum Listener<T> {
    #[default]
    Offline,
    Starting {
        at: u64,
        first: bool,
        retry: puck_policy::network::Backoff,
    },
    Ready(T),
}

impl<T> Listener<T> {
    pub fn begin(first: bool) -> Self {
        Self::Starting {
            at: 0,
            first,
            retry: Default::default(),
        }
    }

    /// An attempt is made once when due. Preserve the first-login flag
    /// across failures so a delayed start can still show the password page.
    pub fn poll<E>(
        &mut self,
        now: u64,
        open: impl FnOnce() -> Result<T, E>,
    ) -> Option<Result<bool, E>> {
        let Self::Starting { at, first, retry } = self else {
            return None;
        };
        if now < *at {
            return None;
        }
        match open() {
            Ok(server) => {
                let show_login = *first;
                *self = Self::Ready(server);
                Some(Ok(show_login))
            }
            Err(error) => {
                *at = retry.schedule(now);
                Some(Err(error))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_start_preserves_login_and_creates_only_one_server() {
        let mut listener = Listener::begin(true);
        assert_eq!(listener.poll(50, || Err("bind")), Some(Err("bind")));
        for now in [51, 400, 1049] {
            assert_eq!(listener.poll::<()>(now, || panic!("too early")), None);
        }
        assert_eq!(listener.poll(1050, || Ok::<_, ()>(7)), Some(Ok(true)));
        assert!(matches!(listener, Listener::Ready(7)));
        assert_eq!(listener.poll::<()>(60000, || panic!("duplicate")), None);
    }

    #[test]
    fn a_lease_change_discards_an_outstanding_retry() {
        let mut listener = Listener::begin(false);
        let mut times = Vec::new();
        for now in 0..100_000 {
            listener.poll::<()>(now, || {
                times.push(now);
                Err(())
            });
        }
        assert_eq!(
            times,
            [0, 1000, 2000, 3000, 5000, 9000, 17000, 33000, 63000, 93000]
        );
        listener = Listener::Offline;
        assert_eq!(listener.poll::<()>(130_000, || panic!("offline")), None);
        listener = Listener::begin(false);
        assert_eq!(listener.poll(130_001, || Ok::<_, ()>(9)), Some(Ok(false)));
    }
}
