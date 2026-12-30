//! Serialized Home Assistant switch operations. A successful POST is
//! never evidence of state. Only a subsequent read can confirm a goal.
use super::{Command, Decision, Device, Phase, Power, Reading, State};
use crate::config::Config;
use media_clients::assistant::{Outcome, Reading as SwitchReading};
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
pub struct Switches {
    slots: Vec<Slot>,
    pending: Option<Pending>,
    writing: Command,
    sent: u64,
    acknowledged: bool,
    timeout: u64,
    stopped: bool,
}
impl Switches {
    pub fn new(ids: &[String], cfg: &Config) -> Self {
        let mut slots: Vec<_> = ids
            .iter()
            .map(|id| Slot {
                id: id.clone(),
                ..Default::default()
            })
            .collect();
        for guard in &cfg.plan.before_power_change {
            slots[guard.slot].guarded = true;
        }
        Self {
            slots,
            pending: None,
            writing: Command::default(),
            sent: 0,
            acknowledged: false,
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
        let cmd = step.command;
        if self.stopped
            || self.writing.device != Device::None
            || step.phase != Phase::Send
            || cmd.device != Device::Outlet
            || cmd.power == Power::Unknown
        {
            return None;
        }
        let index = usize::from(cmd.slot);
        let slot = self.slots.get_mut(index)?;
        let seen = slot.reading.at(now);
        if slot.id.is_empty() || slot.disabled || seen == Power::Unknown || seen == cmd.power {
            return None;
        }
        self.writing = cmd;
        self.sent = now;
        self.acknowledged = false;
        slot.reading = Reading::default();
        slot.attempted = 0;
        if let Some(p) = &mut self.pending
            && p.index == index
        {
            p.discard = true;
        }
        Some((slot.id.clone(), cmd.power == Power::On))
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
        if self.writing.device != Device::None {
            self.acknowledged = true;
            self.permanent(self.writing.slot as usize, status);
        }
    }
    pub fn read(&mut self, step: Decision, now: u64) -> Option<(usize, String)> {
        if self.pending.is_some() || self.stopped {
            return None;
        }
        let confirming = self.writing.device == Device::Outlet;
        if confirming && (!self.acknowledged || now <= self.sent) {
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
        } else if step.command.device == Device::Outlet {
            let i = usize::from(step.command.slot);
            let slot = self.slots.get_mut(i)?;
            if slot.id.is_empty() || slot.disabled || slot.attempted == step.attempt {
                return None;
            }
            match step.phase {
                Phase::Confirming | Phase::Finishing
                    if confirming
                        && self.writing.slot == step.command.slot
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
    pub fn record_read(&mut self, reply: &SwitchReading, now: u64) -> bool {
        let Some(read) = self.pending.take() else {
            return false;
        };
        if self.stopped {
            return false;
        }
        if let Err(error) = reply
            && self.permanent(read.index, error.outcome())
        {
            return false;
        }
        if read.discard {
            return false;
        }
        let value = match reply {
            Ok(state) if now.saturating_sub(read.start) <= self.timeout => {
                match state.state.as_str() {
                    "on" => Power::On,
                    "off" => Power::Off,
                    _ => Power::Unknown,
                }
            }
            _ => Power::Unknown,
        };
        let slot = &mut self.slots[read.index];
        if !slot.reading.record(value, read.start, now) || value == Power::Unknown {
            return false;
        }
        if self.writing.device == Device::Outlet && self.writing.slot as usize == read.index {
            self.writing = Command::default();
        }
        slot.attempted = 0;
        true
    }
}
