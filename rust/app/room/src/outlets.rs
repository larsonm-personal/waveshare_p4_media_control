//! Serialized Home Assistant switch operations. A successful POST is
//! never evidence of state. Only a subsequent read can confirm a goal.
use super::{Command, Decision, OutletCommand, Phase, Power, Reading, State};
use home_observer::Outcome;
use puck_config::Config;
use puck_policy::scene::MAX_AGE;

#[derive(Default)]
struct Slot {
    id: String,
    reading: Reading<Power>,
    attempted: u32,
    guarded: bool,
    disabled: bool,
}
struct Pending {
    index: usize,
    start: u64,
    discard: bool,
}
struct Write {
    target: OutletCommand,
    sent: u64,
    acknowledged: bool,
}

pub struct Switches {
    slots: Vec<Slot>,
    pending: Option<Pending>,
    writing: Option<Write>,
    timeout: u64,
    stopped: bool,
}
impl Switches {
    pub fn new(ids: impl IntoIterator<Item = String>, cfg: &Config) -> Self {
        let mut slots: Vec<_> = ids
            .into_iter()
            .map(|id| Slot {
                id,
                ..Default::default()
            })
            .collect();
        for guard in &cfg.plan.before_power_change {
            slots[guard.slot].guarded = true;
        }
        Self {
            slots,
            pending: None,
            writing: None,
            timeout: cfg.timeout,
            stopped: false,
        }
    }
    pub fn start_scene(&mut self) {
        if let Some(read) = &mut self.pending {
            read.discard = true;
        }
        for slot in &mut self.slots {
            slot.reading = Reading::default();
            slot.attempted = 0;
        }
    }
    pub fn sample(&self, seen: &mut State) {
        seen.switches.clear();
        seen.switches
            .extend(self.slots.iter().map(|s| s.reading.clone()));
    }
    pub fn waiting(&self) -> Command {
        self.writing
            .as_ref()
            .map_or(Command::None, |write| Command::Outlet(write.target))
    }
    pub fn stopped(&self) -> bool {
        self.stopped
    }
    pub fn stop(&mut self) {
        self.stopped = true;
        for slot in &mut self.slots {
            slot.reading = Reading::default();
        }
    }
    pub fn begin_write(&mut self, step: Decision, now: u64) -> Option<(String, bool)> {
        if self.stopped || self.writing.is_some() || step.phase != Phase::Send {
            return None;
        }
        let target = step.command.outlet()?;
        let index = usize::from(target.slot);
        let slot = self.slots.get_mut(index)?;
        let seen = slot.reading.at(now);
        if slot.id.is_empty()
            || slot.disabled
            || seen == Power::Unknown
            || seen == Power::from(target.on)
        {
            return None;
        }
        self.writing = Some(Write {
            target,
            sent: now,
            acknowledged: false,
        });
        slot.reading = Reading::default();
        slot.attempted = 0;
        if let Some(p) = &mut self.pending
            && p.index == index
        {
            p.discard = true;
        }
        Some((slot.id.clone(), target.on))
    }
    fn permanent(&mut self, index: usize, outcome: Outcome) -> bool {
        match outcome {
            Outcome::StopSession => self.stop(),
            Outcome::StopEntity => {
                let s = &mut self.slots[index];
                s.disabled = true;
                s.reading = Reading::default();
            }
            _ => return false,
        }
        true
    }
    pub fn record_write(&mut self, status: Outcome) {
        if let Some(write) = &mut self.writing {
            write.acknowledged = true;
            let index = usize::from(write.target.slot);
            self.permanent(index, status);
        }
    }
    pub fn read(&mut self, step: Decision, now: u64) -> Option<(usize, String)> {
        if self.pending.is_some() || self.stopped {
            return None;
        }
        if let Some(write) = &self.writing
            && (!write.acknowledged || now <= write.sent)
        {
            return None;
        }
        let half = now + MAX_AGE / 2;
        let index = if step.phase == Phase::Ready {
            // A disconnected goal may leave an accepted write. Observe
            // after rejoin without dispatching it again.
            let i = self.slots.iter().position(|s| {
                !s.disabled
                    && !s.id.is_empty()
                    && s.attempted == 0
                    && (s.reading.at(now) == Power::Unknown || s.reading.expired(half))
            })?;
            self.slots[i].attempted = 1;
            i
        } else if let Command::Outlet(target) = step.command {
            let i = usize::from(target.slot);
            let slot = self.slots.get_mut(i)?;
            if slot.id.is_empty() || slot.disabled || slot.attempted == step.attempt {
                return None;
            }
            match step.phase {
                Phase::Confirming | Phase::Finishing
                    if self
                        .writing
                        .as_ref()
                        .is_some_and(|write| write.target.slot == target.slot)
                        && step.remaining != 0 => {}
                Phase::Missing => {}
                _ => return None,
            }
            slot.attempted = step.attempt;
            i
        } else if step.phase == Phase::Lead {
            self.slots.iter().position(|s| {
                s.guarded
                    && s.reading.at(now) == Power::Off
                    && s.reading.expired(now + step.remaining)
                    && s.reading.expired(half)
            })?
        } else {
            return None;
        };
        self.pending = Some(Pending {
            index,
            start: now,
            discard: false,
        });
        Some((index, self.slots[index].id.clone()))
    }
    pub fn record_read(&mut self, reply: Result<bool, Outcome>, now: u64) -> bool {
        let Some(read) = self.pending.take() else {
            return false;
        };
        if self.stopped {
            return false;
        }
        if let Err(outcome) = reply
            && self.permanent(read.index, outcome)
        {
            return false;
        }
        if read.discard {
            return false;
        }
        let value = match reply {
            Ok(on) if now.saturating_sub(read.start) <= self.timeout => super::on(on),
            _ => Power::Unknown,
        };
        let slot = &mut self.slots[read.index];
        if !slot.reading.record(value, read.start, now) || value == Power::Unknown {
            return false;
        }
        if self
            .writing
            .as_ref()
            .is_some_and(|write| usize::from(write.target.slot) == read.index)
        {
            self.writing = None;
        }
        slot.attempted = 0;
        true
    }
}
