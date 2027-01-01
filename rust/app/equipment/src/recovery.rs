//! Boot-local evidence owned by the room task. No worker, browser or
//! persistent store owns a reference. Times are monotonic boot milliseconds.
use crate::{Completed, Completion, Endpoint, Job, Notifications, Op, Sample, Worker};
use puck_room::device::{Order, Outcome};
use std::collections::VecDeque;

mod report;

const LIMIT: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StationState {
    Offline,
    Online,
    Replaced,
    SetupFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retry {
    Https,
    Identity,
    Approval,
    Setup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Web {
    Starting,
    Retry(Retry),
    Ready,
    Offline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Waiting,
    Reporting,
    Failed,
    Stale,
    Degraded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Station(StationState),
    Listener(Web),
    Watching(bool),
    Rebound(Endpoint),
    Removed(Endpoint),
    Service(Endpoint, Health),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub ms: u64,
    pub change: Change,
}

/// Cumulative across lease changes and ring eviction. A report describes
/// the worker result. Observations are independent of command attribution.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub queued: u32,
    pub reports: u32,
    pub uncertain: u32,
    pub rejected: u32,
    pub changes: u32,
}

pub struct Recovery {
    entries: VecDeque<Entry>,
    overwritten: u32,
    retries: u32,
    online: Option<bool>,
    web: Option<Web>,
    watching: bool,
    services: [Option<Health>; Endpoint::ALL.len()],
    counts: [Counts; Endpoint::ALL.len()],
}

impl Default for Recovery {
    fn default() -> Self {
        Self {
            entries: VecDeque::with_capacity(LIMIT),
            overwritten: 0,
            retries: 0,
            online: None,
            web: None,
            watching: true,
            services: Default::default(),
            counts: Default::default(),
        }
    }
}

impl Recovery {
    pub fn entries(&self) -> impl ExactSizeIterator<Item = &Entry> {
        self.entries.iter()
    }
    pub fn overwritten(&self) -> u32 {
        self.overwritten
    }
    pub fn retries(&self) -> u32 {
        self.retries
    }
    pub fn counts(&self, id: Endpoint) -> Counts {
        self.counts[id as usize]
    }

    fn push(&mut self, ms: u64, change: Change) {
        // A room update can use the tick captured just before a rebind.
        let ms = self.entries.back().map_or(ms, |last| last.ms.max(ms));
        if self.entries.len() == LIMIT {
            self.entries.pop_front();
            self.overwritten = self.overwritten.saturating_add(1);
        }
        self.entries.push_back(Entry { ms, change });
    }

    /// Called on setup and on distinct station observations only. The
    /// station owner compares lease details before discarding the old one.
    pub fn lease(&mut self, ms: u64, online: bool) {
        if !online && self.online == Some(false) {
            return;
        }
        let state = match (self.online, online) {
            (_, false) => StationState::Offline,
            (Some(true), true) => StationState::Replaced,
            (_, true) => StationState::Online,
        };
        self.retire(ms);
        self.online = Some(online);
        self.push(ms, Change::Station(state));
    }

    pub fn setup_failed(&mut self, ms: u64) {
        self.retire(ms);
        self.online = Some(false);
        if !self
            .entries
            .back()
            .is_some_and(|e| e.change == Change::Station(StationState::SetupFailed))
        {
            self.push(ms, Change::Station(StationState::SetupFailed));
        }
    }

    fn retire(&mut self, ms: u64) {
        self.services.fill(None);
        if self.web.is_some() {
            self.listener(ms, Web::Offline);
        }
    }

    pub fn listener(&mut self, ms: u64, state: Web) {
        if matches!(state, Web::Retry(_)) {
            self.retries = self.retries.saturating_add(1);
        }
        if self.web != Some(state) {
            self.web = Some(state);
            self.push(ms, Change::Listener(state));
        }
    }

    pub fn watch(&mut self, ms: u64, active: bool) {
        if self.watching != active {
            self.services.fill(None);
            self.watching = active;
            self.push(ms, Change::Watching(active));
        }
    }

    pub fn bind(&mut self, ms: u64, id: Endpoint, linked: bool) {
        if !self.watching || self.online != Some(true) {
            return;
        }
        let slot = &mut self.services[id as usize];
        let previous = slot.is_some();
        *slot = linked.then_some(Health::Waiting);
        if previous {
            self.push(
                ms,
                if linked {
                    Change::Rebound(id)
                } else {
                    Change::Removed(id)
                },
            );
        } else if linked {
            self.push(ms, Change::Service(id, Health::Waiting));
        }
    }

    pub fn observe(&mut self, ms: u64, id: Endpoint, state: Health, changed: bool) {
        let Some(old) = self.services[id as usize] else {
            return;
        };
        if changed && old != Health::Waiting {
            let counts = &mut self.counts[id as usize];
            counts.changes = counts.changes.saturating_add(1);
        }
        if state != old {
            self.services[id as usize] = Some(state);
            self.push(ms, Change::Service(id, state));
        }
    }

    fn queued(&mut self, id: Endpoint) {
        let counts = &mut self.counts[id as usize];
        counts.queued = counts.queued.saturating_add(1);
    }

    /// Only completions drained from the current subscription reach here.
    fn reported(&mut self, id: Endpoint, outcome: Outcome) {
        let counts = &mut self.counts[id as usize];
        counts.reports = counts.reports.saturating_add(1);
        match outcome {
            Outcome::Uncertain => counts.uncertain = counts.uncertain.saturating_add(1),
            Outcome::Refused | Outcome::Blocked => {
                counts.rejected = counts.rejected.saturating_add(1)
            }
            _ => {}
        }
    }
}

impl Job {
    /// Route and guard reads can carry the same order as a later send.
    fn control_target(&self) -> Option<Endpoint> {
        let submitted = self.submitted.as_ref()?;
        if !matches!(self.op, Op::Send) || matches!(submitted.order, Order::Read | Order::Check(_))
        {
            return None;
        }
        Some(submitted.target.into())
    }
}

// Keep the recorder on the calling task. No shared log or extra lock.
// A retired queue can discard a completion, so reports may trail submissions.
impl<N: Notifications> Worker<N> {
    pub fn submit_tracked(&self, job: Job, log: &mut Recovery) -> Result<(), Box<Job>> {
        let target = job.control_target();
        self.submit(job)?;
        if let Some(id) = target {
            log.queued(id);
        }
        Ok(())
    }

    pub fn read_tracked(
        &self,
        sample: &mut Sample,
        log: &mut Recovery,
    ) -> (bool, Option<Completion>) {
        let (updated, result) = self.read(sample);
        if let Some(done) = &result
            && let Completed::Send(job) = &done.request
            && let Some(id) = job.control_target()
        {
            log.reported(id, done.response.delivery);
        }
        (updated, result)
    }
}

#[cfg(test)]
mod tests;
