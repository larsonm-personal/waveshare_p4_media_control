//! One outstanding request per device. No job holds the queue mutex
//! while the client is polling or waiting for a remote peer.
use super::{Cancellation, Completion, Job, Op, Pin, Reservation, Response, Sample, Sources};
use crate::{device::timing, prelude::*};
use std::sync::{
    Arc, Mutex,
    atomic::{
        AtomicBool, AtomicU32,
        Ordering::{AcqRel, Acquire, Release},
    },
};

/// Recheck the captured device generations before a driver writes anything.
pub struct Check<'a> {
    queue: &'a Mutex<Queue>,
    revision: &'a AtomicU32,
    revoked: &'a AtomicBool,
    version: u32,
    sources: &'a Sources,
}
impl Check<'_> {
    pub fn cancelled(&self) -> bool {
        self.revision.load(Acquire) != self.version
            || self.revoked.load(Acquire)
            || !self.sources.current()
    }
    pub fn waiting(&self) -> bool {
        self.queue.lock().unwrap().next.is_some()
    }
}
pub trait Driver {
    fn reset(&mut self, config: &Json);
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response;
    fn period(&self) -> u32;
}
#[derive(Default)]
struct Queue {
    config: Json,
    sample: Option<Sample>,
    busy: Option<Reservation>,
    next: Option<Job>,
    reply: Option<Completion>,
}
/// Task notification is the only platform-specific part of the queue.
pub trait Notifications {
    fn wake_worker(&self);
    fn wake_room(&self);
}

pub struct Worker<N> {
    queue: Mutex<Queue>,
    pub notify: N,
    version: AtomicU32,
    serial: Arc<AtomicU32>,
    revoked: AtomicBool,
}
impl<N: Notifications> Worker<N> {
    pub fn new(notify: N) -> Self {
        Self {
            queue: Mutex::default(),
            notify,
            version: AtomicU32::new(1),
            serial: Arc::new(AtomicU32::new(1)),
            revoked: AtomicBool::new(false),
        }
    }
    pub fn configure(&self, config: Json) {
        let mut queue = self.queue.lock().unwrap();
        self.version.fetch_add(1, AcqRel);
        self.serial.fetch_add(1, AcqRel);
        self.revoked.store(false, Release);
        *queue = Queue {
            config,
            sample: Some(Sample::default()),
            ..Queue::default()
        };
        drop(queue);
        self.notify.wake_room();
        self.refresh();
    }
    pub fn revoke(&self, cancellation: Cancellation) {
        let q = self.queue.lock().unwrap();
        if q.busy.and_then(Reservation::cancellation) == Some(cancellation) {
            self.revoked.store(true, Release);
            drop(q);
            self.notify.wake_room();
        }
    }
    pub fn busy(&self) -> bool {
        self.queue.lock().unwrap().busy.is_some()
    }
    pub fn scene_pending(&self) -> bool {
        matches!(
            self.queue.lock().unwrap().busy,
            Some(Reservation::Scene { .. })
        )
    }
    pub fn pin(&self, s: &Sample) -> Pin {
        Pin::new(&self.serial, s.generation)
    }
    pub fn link_pin(&self) -> Pin {
        Pin::latest(&self.serial)
    }
    pub fn generation(&self) -> u32 {
        self.serial.load(Acquire)
    }
    pub fn refresh(&self) {
        self.notify.wake_worker();
    }
    pub fn submit(&self, job: Job) -> std::result::Result<(), Box<Job>> {
        let mut q = self.queue.lock().unwrap();
        if q.busy.is_some() {
            return Err(Box::new(job));
        }
        q.busy = Some(job.reservation);
        q.next = Some(job);
        drop(q);
        self.refresh();
        Ok(())
    }
    pub fn read(&self, current: &mut Sample) -> (bool, Option<Completion>) {
        let mut q = self.queue.lock().unwrap();
        let Some(sample) = q.sample.take() else {
            return (false, None);
        };
        if sample.heartbeat {
            if current.sampled == sample.sampled {
                return (false, None);
            }
            current.sampled = sample.sampled;
            current.heartbeat = true;
            return (true, None);
        }
        *current = sample;
        let reply = q.reply.take();
        if reply.is_some() {
            q.busy = None;
            self.revoked.store(false, Release);
        }
        (true, reply)
    }
}

/// The observation and source history belong to the task that owns
/// the client. They are never shared with the room or LVGL.
#[derive(Default)]
pub struct Runner {
    revision: u32,
    observed: Sample,
    last_source: u32,
}

impl Runner {
    /// Return the driver's poll interval. A link change during network I/O
    /// discards that response and immediately re-enters with the new link.
    pub fn step<N: Notifications>(
        &mut self,
        worker: &Worker<N>,
        driver: &mut dyn Driver,
        clock: impl FnOnce() -> u64,
    ) -> Option<u32> {
        let (mut job, profile) = {
            let mut queue = worker.queue.lock().unwrap();
            let version = worker.version.load(Acquire);
            let profile = (self.revision != version).then(|| queue.config.clone());
            self.revision = version;
            (queue.next.take().unwrap_or_default(), profile)
        };
        let changed = profile.is_some();
        let sending = job.op == Op::Send;
        if sending {
            timing::mark("worker", 0);
        }
        if let Some(config) = profile {
            self.observed = Sample::default();
            driver.reset(&config);
        }
        self.observed.heartbeat = false;
        let check = Check {
            queue: &worker.queue,
            revision: &worker.version,
            revoked: &worker.revoked,
            version: self.revision,
            sources: &job.sources,
        };
        let mut response = if job.expired(clock()) {
            Response::failed("Request expired. Nothing sent.")
        } else if check.cancelled() {
            Response::default()
        } else if let Some(inspect) = job.inspect.take() {
            inspect()
        } else {
            driver.run(&job, &mut self.observed, &check)
        };
        let confirm = !changed
            && job.op == Op::Poll
            && self.observed.heartbeat
            && self.observed.sampled != 0
            && self.observed.source == self.last_source;
        {
            let mut queue = worker.queue.lock().unwrap();
            if self.revision != worker.version.load(Acquire) {
                return None;
            }
            if confirm {
                // Refresh the time without overwriting unread data or changing
                // the time of a solicited receipt.
                let slot = queue.sample.get_or_insert_with(|| Sample {
                    heartbeat: true,
                    ..Sample::default()
                });
                slot.sampled = self.observed.sampled;
            } else {
                self.observed.heartbeat = false;
                if self.last_source != self.observed.source {
                    self.last_source = self.observed.source;
                    worker.serial.fetch_add(1, AcqRel);
                }
                let mut sample = self.observed.clone();
                sample.generation = worker.generation();
                if response.evidence.operation != 0 {
                    response.evidence.source = u64::from(sample.generation);
                }
                for s in &mut sample.switches {
                    s.source = u64::from(sample.generation);
                }
                queue.sample = Some(sample);
                if job.op != Op::Poll {
                    queue.reply = Some(Completion { job, response });
                }
            }
        }
        if sending {
            timing::mark("complete", 0);
        }
        if !confirm {
            worker.notify.wake_room();
        }
        Some(driver.period())
    }
}
