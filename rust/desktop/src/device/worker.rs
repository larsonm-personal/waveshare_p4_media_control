//! One outstanding request per screen. Connections stay on their owner
//! thread. Completion carries the dispatch time so an old read cannot
//! become fresh just because the window finished painting.
use super::Result;
use std::{
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
};

pub(super) struct Worker<Q, R> {
    tx: SyncSender<Q>,
    rx: Receiver<R>,
    started: Option<u64>,
}
impl<Q: Send + 'static, R: Send + 'static> Worker<Q, R> {
    pub fn new<F: FnMut(Q) -> R + 'static>(
        start: impl FnOnce() -> F + Send + 'static,
    ) -> Result<Self> {
        let (tx, requests) = mpsc::sync_channel(1);
        let (results, rx) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("puck-connection".into())
            .spawn(move || {
                let mut run = start();
                while let Ok(q) = requests.recv() {
                    if results.send(run(q)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| "Cannot start a connection worker.")?;
        Ok(Self {
            tx,
            rx,
            started: None,
        })
    }
    pub fn busy(&self) -> bool {
        self.started.is_some()
    }
    pub fn launch(&mut self, request: Q, now: u64) {
        assert!(!self.busy());
        // A disconnected worker becomes a failed reading on the next
        // poll. Never start another command in response to a lost reply.
        let _ = self.tx.try_send(request);
        self.started = Some(now);
    }
    pub fn take(&mut self) -> Option<(u64, Option<R>)> {
        let start = self.started?;
        let result = match self.rx.try_recv() {
            Ok(value) => Some(value),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => None,
        };
        self.started = None;
        Some((start, result))
    }
}
