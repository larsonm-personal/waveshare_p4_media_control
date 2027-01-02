//! One revision of one worker's observation. Readers keep immutable player
//! data alive while the socket advances. Outlet evidence is stamped locally
//! for the receiving queue, so only that small list is copied by value.
use super::ReceiverSample;
use media_transport::now;
use player_clients::{android, cast, heos, webos};
use puck_policy::assistant::Observation;
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct AssistantSample {
    pub notice: Option<&'static str>,
    pub paused: bool,
    pub lighting: Option<Arc<[String]>>,
    pub switches: Vec<Observation>,
    pub(crate) off: super::guard::OffReadings,
}

#[derive(Clone, Default)]
pub enum Snapshot {
    #[default]
    Empty,
    Receiver(ReceiverSample),
    Tv(Arc<webos::Reading>),
    Shield(Arc<android::Reading>),
    Assistant(AssistantSample),
    Cast(Arc<cast::Reading>),
    Heos(heos::Report),
    Failed(&'static str),
}

#[derive(Clone, Default)]
pub struct Sample {
    pub snapshot: Snapshot,
    pub sampled: u64,
    pub received: u64,
    pub signal_at: u64,
    pub source: u32,
    pub generation: u32,
    pub heartbeat: bool,
    /// A new report has started. Keep the last complete display sample
    /// and its age, but do not use it to dispatch a routed command.
    pub route_pending: bool,
}

impl Sample {
    pub fn failed(message: &'static str) -> Self {
        Self {
            snapshot: Snapshot::Failed(message),
            sampled: now(),
            ..Self::default()
        }
    }

    pub fn receiver(&self) -> Option<&ReceiverSample> {
        match &self.snapshot {
            Snapshot::Receiver(r) => Some(r),
            _ => None,
        }
    }

    pub fn tv(&self) -> Option<&webos::Reading> {
        match &self.snapshot {
            Snapshot::Tv(r) => Some(r),
            _ => None,
        }
    }

    /// Treat a poll as a heartbeat only when both the connection revision
    /// and the full display state still match. Metadata such as a port label
    /// or the input socket can change without changing the selected source.
    pub fn television(
        &mut self,
        next: Option<&webos::Reading>,
        revision: u32,
        poll: bool,
        at: u64,
    ) {
        self.route_pending = false;
        self.heartbeat = false;
        if let Some(r) = next {
            if self.source == revision && self.tv() == Some(r) {
                self.heartbeat = poll && self.sampled != 0;
            } else {
                self.snapshot = Snapshot::Tv(Arc::new(r.clone()));
            }
        } else {
            self.snapshot = Snapshot::Failed("TV disconnected. Power unknown.");
        }
        self.source = revision;
        self.sampled = at;
    }

    pub fn shield(&mut self, r: &android::Reading, poll: bool, at: u64) {
        self.route_pending = false;
        if matches!(&self.snapshot, Snapshot::Shield(old) if old.revision == r.revision && old.text_revision == r.text_revision)
        {
            self.heartbeat = poll && self.sampled != 0;
        } else {
            self.heartbeat = false;
            self.snapshot = Snapshot::Shield(Arc::new(r.clone()));
        }
        self.source = r.revision;
        self.sampled = at;
    }

    pub fn switches(&self) -> &[Observation] {
        match &self.snapshot {
            Snapshot::Assistant(a) => &a.switches,
            _ => &[],
        }
    }

    pub fn switches_mut(&mut self) -> &mut [Observation] {
        match &mut self.snapshot {
            Snapshot::Assistant(a) => &mut a.switches,
            _ => &mut [],
        }
    }

    /// Polls and targeted reads may each be the first operation after linking.
    pub fn assistant_mut(&mut self) -> &mut AssistantSample {
        if !matches!(self.snapshot, Snapshot::Assistant(_)) {
            self.snapshot = Snapshot::Assistant(AssistantSample::default());
        }
        let Snapshot::Assistant(data) = &mut self.snapshot else {
            unreachable!()
        };
        data
    }
}
