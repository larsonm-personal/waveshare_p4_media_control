//! One synchronous request at a time from an HTTP handler to its controller.
//! The listener and the queue belong to the same network lease.
use crate::{Answer, Problem};
use std::sync::mpsc::{self, Receiver, SyncSender};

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

impl<C> Client<C> {
    /// Wake the controller only after a successful enqueue. Only owned
    /// results may leave the controller. Never retry a dropped operation.
    pub fn call<T: Send + 'static>(
        &self,
        wake: impl FnOnce(),
        work: impl FnOnce(&mut C) -> Answer<T> + Send + 'static,
    ) -> Answer<T> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.0
            .send(Box::new(move |controller| {
                let _ = tx.send(work(controller));
            }))
            .map_err(|_| Problem::new("Webmin unavailable. Check network settings.", 503))?;
        wake();
        rx.recv().map_err(|_| Problem::new("Webmin closed.", 503))?
    }
}
