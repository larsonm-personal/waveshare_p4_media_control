//! Receive and match off the room task. Only the owner can publish results.
use super::*;

type Outcome = Result<Report, Error>;

pub(super) enum Update {
    Ready(usize),
    Searching,
    Done(Arc<Batch>, Outcome),
    Failed,
}

pub struct Job {
    pub(super) generation: Arc<AtomicU32>,
    pub(super) revision: u32,
    pub(super) deadline: u64,
    pub(super) goal: usize,
    pub(super) sample: Sample,
    pub(super) mount: Mount,
    pub(super) filter: &'static str,
    pub(super) batch: Arc<Batch>,
    pub(super) tx: SyncSender<Update>,
}

impl Job {
    pub(super) fn current(&self, now: u64) -> bool {
        now < self.deadline
            && self.generation.load(Ordering::Acquire) == self.revision
            && self.mount.strong_count() != 0
    }

    pub(super) fn search(&self, clock: &impl Fn() -> u64) -> Outcome {
        if !self.current(clock()) || self.sample == Sample::Absent {
            return Err(Error::Unavailable);
        }
        let captures = std::array::from_fn(|i| self.batch.records()[i].capture());
        let query = Query::new(captures, Options::default())?;
        let demo = (self.sample != Sample::Shared).then(|| sample::pack(self.sample));
        let length = if let Some(bytes) = &demo {
            bytes.len()
        } else {
            self.mount
                .upgrade()
                .and_then(|pack| pack.as_ref().as_ref().map(Vec::len))
                .ok_or(Error::Unavailable)?
        };
        let mut offset = 0;
        #[cfg(target_os = "espidf")]
        let mut yield_at = clock() + 6;
        query.search(
            length,
            |chunk| {
                // The room owner can run at lower priority. Give it a
                // scheduling point before acquiring the next mount lease.
                #[cfg(target_os = "espidf")]
                if clock() >= yield_at {
                    crate::platform::task::pause(1);
                    yield_at = clock() + 6;
                }
                if !self.current(clock()) {
                    return Err(Error::Unavailable);
                }
                // Only hold a strong mount reference for this refill.
                let mount = self.mount.upgrade().ok_or(Error::Unavailable)?;
                let bytes = demo
                    .as_ref()
                    .or(mount.as_ref().as_ref())
                    .ok_or(Error::Unavailable)?;
                let end = offset + chunk.len();
                chunk.copy_from_slice(bytes.get(offset..end).ok_or(Error::InvalidIndex)?);
                offset = end;
                Ok(())
            },
            self.filter,
            &KEYS,
        )
    }

    pub fn run(mut self, clock: impl Fn() -> u64, wake: impl Fn()) {
        if self.goal != 0 {
            let batch = ir_history::fixture::capture(
                self.goal,
                self.sample == Sample::Unknown,
                || self.current(clock()),
                |count| {
                    let _ = self.tx.send(Update::Ready(count));
                    wake();
                },
            );
            let Ok(batch) = batch else {
                let _ = self.tx.send(Update::Failed);
                return;
            };
            self.batch = Arc::new(batch);
        }
        if !self.current(clock()) {
            return;
        }
        let result = if self.goal == 1 {
            Ok(Report::default())
        } else {
            let _ = self.tx.send(Update::Searching);
            wake();
            #[cfg(target_os = "espidf")]
            let stats = measurement::Start::new();
            let result = self.search(&clock);
            #[cfg(target_os = "espidf")]
            stats.report(self.current(clock()));
            result
        };
        if self.current(clock()) {
            let _ = self.tx.send(Update::Done(self.batch, result));
        }
    }
}

#[cfg(target_os = "espidf")]
mod measurement {
    use crate::platform::{
        heap::{Heap, Monitor},
        micros,
    };
    pub struct Start {
        _monitor: Option<Monitor>,
        free: u32,
        time: u64,
    }
    impl Start {
        pub fn new() -> Self {
            println!("IR match begin");
            Self {
                _monitor: Monitor::start().ok(),
                free: Heap::Byte.snapshot().free,
                time: micros(),
            }
        }
        pub fn report(self, current: bool) {
            let elapsed = micros() - self.time;
            let heap = Heap::Byte.snapshot();
            println!(
                "IR match us={elapsed} heap_before={} heap_min={} local={} current={current}",
                self.free,
                heap.minimum,
                self._monitor.is_some()
            );
        }
    }
}
