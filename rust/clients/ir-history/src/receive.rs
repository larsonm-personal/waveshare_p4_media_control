//! One local request, one encrypted connection, one or four private observations.
//! A failed attempt drops all working data. There is no library writer here.
use crate::history::History;
use ir_match::learning::{Batch, Recording};
use ir_records::Error;
use tokio::time::{Duration, Instant, sleep, timeout_at};

pub const STEPS: [&str; 4] = ["A1", "A2", "B1", "B2"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Cancelled,
    Timeout,
    Peer,
    Network,
    Expired,
    Restart,
    Offline,
    Invalid,
    Repeat,
    Duplicate,
    Late,
    Full,
}

/// Opaque generations supplied by the local owner. Never put its key,
/// receiver address or login in the serial progress report.
#[derive(Clone, Copy)]
pub struct Scope {
    pub peer: u32,
    pub network: u32,
    pub setup: u32,
    pub expires: Instant,
}

pub struct Session<F> {
    pub selected: Scope,
    pub current: F,
    pub press_timeout: Duration,
}

impl<F: FnMut(usize) -> Option<Scope>> Session<F> {
    fn check(&mut self, count: usize, deadline: Instant) -> Result<(), Stop> {
        let active = (self.current)(count).ok_or(Stop::Cancelled)?;
        let now = Instant::now();
        if active.peer != self.selected.peer {
            return Err(Stop::Peer);
        }
        if active.network != self.selected.network {
            return Err(Stop::Network);
        }
        if active.setup != self.selected.setup || now >= self.selected.expires.min(active.expires) {
            return Err(Stop::Expired);
        }
        if now >= deadline {
            return Err(Stop::Timeout);
        }
        Ok(())
    }

    // Keep the same in-flight operation between UI ticks. A tick must
    // never issue a duplicate request or lose part of a response.
    async fn wait<T>(
        &mut self,
        count: usize,
        deadline: Instant,
        op: impl Future<Output = Result<T, Stop>>,
    ) -> Result<T, Stop> {
        let mut task = std::pin::pin!(op);
        loop {
            self.check(count, deadline)?;
            let tick = deadline.min(Instant::now() + Duration::from_millis(50));
            if let Ok(reply) = timeout_at(tick, task.as_mut()).await {
                self.check(count, deadline)?;
                return reply;
            }
        }
    }

    pub async fn learn(self) -> Result<Vec<Recording>, Stop> {
        self.collect(6053, 4, |count, step, limit| {
            println!(
                "IR learn {count}/4 press {step} within {} ms | C cancel",
                limit.as_millis()
            );
        })
        .await
        .map(Batch::into_records)
    }

    pub async fn collect(
        mut self,
        port: u16,
        goal: usize,
        mut ready: impl FnMut(usize, &str, Duration),
    ) -> Result<Batch, Stop> {
        if !matches!(goal, 1 | 4) {
            return Err(Stop::Invalid);
        }
        let mut history = self
            .wait(
                0,
                Instant::now() + Duration::from_secs(5),
                History::open(port),
            )
            .await?;
        let mut cursor = None;
        let mut batch = Batch::default();
        for (count, step) in STEPS.iter().take(goal).enumerate() {
            let mut armed = self
                .wait(
                    count,
                    Instant::now() + Duration::from_secs(2),
                    history.arm(cursor.as_ref()),
                )
                .await?;
            let start = Instant::now();
            let deadline = start + self.press_timeout;
            ready(count, step, self.press_timeout);
            let press = loop {
                if let Some(press) = self.wait(count, deadline, history.next(&armed)).await? {
                    if Duration::from_millis(press.age_ms.into()) > start.elapsed() {
                        return Err(Stop::Late);
                    }
                    break press;
                }
                self.wait(count, deadline, async {
                    sleep(Duration::from_millis(100)).await;
                    Ok(())
                })
                .await?;
            };
            if press.length > batch.remaining() {
                return Err(Stop::Full);
            }
            let mut raw = Vec::new();
            raw.try_reserve_exact(press.length)
                .map_err(|_| Stop::Full)?;
            while raw.len() < press.length {
                self.wait(count, deadline, history.page(&press, &mut raw))
                    .await?;
            }
            batch
                .push(press.id, press.length, raw)
                .map_err(|e| match e {
                    Error::Duplicate => Stop::Duplicate,
                    Error::Identity => Stop::Restart,
                    _ => Stop::Invalid,
                })?;
            armed.accept(press.id);
            cursor = Some(armed);
        }
        self.check(batch.records().len(), self.selected.expires)?;
        Ok(batch)
    }
}
