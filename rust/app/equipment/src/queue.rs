//! One outstanding request per device. No job holds the queue mutex
//! while the client is polling or waiting for a remote peer.
use super::{
    Cancellation, Completed, Completion, Job, Op, Pin, Reservation, Response, Sample, Sources,
    Subscription,
};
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
    pub manual: bool,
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
    fn reset(&mut self, config: &Subscription);
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response;
    fn period(&self) -> u32;
}
#[derive(Default)]
struct Queue {
    config: Subscription,
    manual: bool,
    sample: Option<Sample>,
    busy: Option<Reservation>,
    next: Option<Job>,
    reply: Option<Completion>,
}
/// Task notification is the only platform-specific part of the queue.
pub trait Notifications {
    fn wake_worker(&self);
    fn wake_room(&self);
    fn send_started(&self) {}
    fn send_completed(&self) {}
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
    pub fn configure(&self, config: Subscription) {
        let mut queue = self.queue.lock().unwrap();
        self.version.fetch_add(1, AcqRel);
        self.serial.fetch_add(1, AcqRel);
        self.revoked.store(false, Release);
        let old = std::mem::replace(
            &mut *queue,
            Queue {
                config,
                sample: Some(Sample::default()),
                ..Queue::default()
            },
        );
        drop(queue);
        // Dropping an abandoned setup request can release a full account.
        drop(old);
        self.notify.wake_room();
        self.notify.wake_worker();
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
    /// Identity of the installed subscription. Input and power changes
    /// invalidate command pins but must remain visible as changes on the
    /// same device. A new pairing or network rebind replaces this identity.
    pub fn subscription_version(&self) -> u32 {
        self.version.load(Acquire)
    }
    pub fn generation(&self) -> u32 {
        self.serial.load(Acquire)
    }
    pub fn refresh(&self) {
        self.queue.lock().unwrap().manual = true;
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
        self.notify.wake_worker();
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
        let reply = q.reply.take();
        if reply.is_some() {
            q.busy = None;
            self.revoked.store(false, Release);
        }
        drop(q);
        *current = sample;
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
        let (job, profile, manual) = {
            let mut queue = worker.queue.lock().unwrap();
            let version = worker.version.load(Acquire);
            let profile = (self.revision != version).then(|| queue.config.clone());
            self.revision = version;
            let job = queue.next.take().unwrap_or_default();
            let manual = matches!(job.op, Op::Poll) && std::mem::take(&mut queue.manual);
            (job, profile, manual)
        };
        let changed = profile.is_some();
        let sending = matches!(job.op, Op::Send);
        if sending {
            worker.notify.send_started();
        }
        if let Some(config) = profile {
            self.observed = Sample::default();
            driver.reset(&config);
        }
        let was_pending = self.observed.route_pending;
        self.observed.heartbeat = false;
        let check = Check {
            queue: &worker.queue,
            revision: &worker.version,
            revoked: &worker.revoked,
            version: self.revision,
            sources: &job.sources,
            manual,
        };
        let mut response = if job.expired(clock()) {
            Response::failed("Request expired. Nothing sent.")
        } else if check.cancelled() {
            Response::default()
        } else {
            driver.run(&job, &mut self.observed, &check)
        };
        let confirm = !changed
            && !was_pending
            && !self.observed.route_pending
            && matches!(job.op, Op::Poll)
            && self.observed.heartbeat
            && self.observed.sampled != 0
            && self.observed.source == self.last_source;
        // Build a full update off the mutex. The room can still deliver a
        // touch or cancel a request while this task copies receiver data.
        let update = if confirm {
            None
        } else {
            self.observed.heartbeat = false;
            Some(self.observed.clone())
        };
        let completed = Completed::finish(job);
        let manual_pending;
        {
            let mut queue = worker.queue.lock().unwrap();
            if self.revision != worker.version.load(Acquire) {
                return None;
            }
            // If a queued control won the wake-up, take the explicit
            // refresh on the next pass. A later refresh has its own wake.
            manual_pending = queue.manual;
            if let Some(mut sample) = update {
                // The first fragment revokes pins held by other workers.
                // While waiting, publish the old generation so a fresh
                // press cannot capture the new one before a full report.
                if self.last_source != sample.source || (sample.route_pending && !was_pending) {
                    self.last_source = sample.source;
                    worker.serial.fetch_add(1, AcqRel);
                }
                if !sample.route_pending {
                    sample.generation = worker.generation();
                    self.observed.generation = sample.generation;
                }
                let source = u64::from(sample.generation);
                if response.evidence.operation != 0 {
                    response.evidence.source = source;
                }
                for s in sample.switches_mut() {
                    s.source = source;
                }
                let retired = queue.sample.replace(sample);
                if let Some(request) = completed {
                    queue.reply = Some(Completion { request, response });
                }
                drop(queue);
                drop(retired);
            } else {
                // Refresh the time without overwriting unread data or changing
                // the time of a solicited receipt.
                let slot = queue.sample.get_or_insert_with(|| Sample {
                    heartbeat: true,
                    ..Sample::default()
                });
                slot.sampled = self.observed.sampled;
            }
        }
        if sending {
            worker.notify.send_completed();
        }
        if !confirm {
            worker.notify.wake_room();
        }
        if manual_pending {
            return None;
        }
        Some(driver.period())
    }
}
