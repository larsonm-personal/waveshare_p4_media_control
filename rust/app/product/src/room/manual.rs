use super::*;
use crate::config::Config;
use media_clients::denon::{Command as Avr, Compression, Reading as Receiver, Zone};
mod delivery;
pub(crate) use delivery::{ButtonDelivery, ButtonLabel};
mod lighting;
pub(crate) use lighting::LightFeedback;
pub use lighting::{LightingResult, Lights};
mod outlet;
pub use outlet::AccessoryGoal;
use std::sync::Arc;

pub(crate) struct ReceiverSource {
    zone: Zone,
    codec: String,
}
impl ReceiverSource {
    pub fn new(r: &Receiver) -> Self {
        Self {
            zone: r.zone.clone(),
            codec: r
                .signal
                .as_ref()
                .map(|s| s.codec.clone())
                .unwrap_or_default(),
        }
    }
    pub fn matches(&self, r: &Receiver) -> bool {
        self.zone.same_source(&r.zone) && r.signal.as_ref().is_some_and(|s| self.codec == s.codec)
    }
}
pub struct Manual {
    pub compression: CompressionGoal,
    pub accessories: AccessoryGoal,
    pub lights: Lights,
}
impl Manual {
    pub fn new(cfg: Arc<Config>) -> Self {
        Self {
            compression: CompressionGoal {
                timeout: cfg.timeout,
                limit: cfg.max_attempts,
                ..Default::default()
            },
            accessories: AccessoryGoal::new(cfg),
            lights: Lights::default(),
        }
    }
    pub fn cancel(&mut self, now: u64, log: &mut Log, reason: &str) {
        self.compression.cancel(now, log, reason);
        self.accessories.cancel(now, log, reason);
    }
}
struct Goal {
    level: Compression,
    source: ReceiverSource,
    attempts: u32,
    due: u64,
}
#[derive(Default)]
pub struct CompressionGoal {
    goal: Option<Goal>,
    limit: u32,
    timeout: u64,
    pub notice: String,
    pub until: u64,
}
impl CompressionGoal {
    pub fn pending(&self) -> bool {
        self.goal.is_some()
    }
    pub fn next_check(&self) -> u64 {
        self.goal.as_ref().map_or(0, |g| g.due)
    }
    fn finish(&mut self, now: u64, log: &mut Log, result: &str) {
        let Some(g) = self.goal.take() else { return };
        let level = g.level.label();
        self.notice = format!("DRC {level} {result}");
        self.until = now.saturating_add(puck_policy::direct::NOTICE);
        log.line(
            now,
            format!("{} {result}", ButtonLabel::Compression(g.level)),
        );
    }
    pub fn cancel(&mut self, now: u64, log: &mut Log, reason: &str) {
        if self.pending() {
            self.finish(now, log, &format!("cancelled. {reason}"));
        }
        self.until = 0;
    }
    pub fn request(&mut self, level: Compression, r: &Receiver, now: u64, log: &mut Log) -> bool {
        if r.compression_block(Some(level)).is_some()
            || self
                .goal
                .as_ref()
                .is_some_and(|g| g.level == level && g.source.matches(r))
        {
            return false;
        }
        self.cancel(now, log, "New target");
        self.goal = Some(Goal {
            level,
            source: ReceiverSource::new(r),
            attempts: 0,
            due: 0,
        });
        true
    }
    pub fn poll(
        &mut self,
        r: Option<&Receiver>,
        now: u64,
        log: &mut Log,
        allow: bool,
    ) -> (Option<Compression>, bool) {
        let Some(g) = self.goal.as_mut() else {
            return (None, false);
        };
        let Some(r) = r.filter(|r| g.source.matches(r)) else {
            self.cancel(now, log, "Source changed or unavailable");
            return (None, false);
        };
        if let Some(reason) = r.compression_block(Some(g.level)) {
            self.cancel(now, log, reason);
        } else if r.matches(Avr::Compression(g.level)) == Some(true) {
            let message = if g.attempts > 0 {
                "confirmed"
            } else {
                "already set"
            };
            self.finish(now, log, message);
            return (None, true);
        } else if now >= g.due {
            if g.attempts >= self.limit {
                self.finish(now, log, "timed out");
            } else if allow {
                g.attempts += 1;
                g.due = now.saturating_add(self.timeout);
                return (Some(g.level), false);
            }
        }
        (None, false)
    }
    pub fn sent(&self, now: u64, log: &mut Log, channel: &str, lost: bool) {
        if let Some(g) = &self.goal {
            let delivery = ButtonDelivery {
                attempt: g.attempts,
                limit: self.limit,
                channel,
                lost,
                check: Some(self.timeout),
            };
            delivery.record(now, log, ButtonLabel::Compression(g.level));
        }
    }
}
