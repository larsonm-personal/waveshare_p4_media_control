//! Synthetic equipment state persists independently of controller sessions.
use crate::{config::Config, prelude::*, room::*};
use media_clients::denon::{
    self as avr, Command as Avr, Compression, DynamicVolume, Input, Power as AvrPower,
};
mod player;
pub use player::Player;
mod pending;
use pending::Pending;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum TvLink {
    #[default]
    Independent,
    Standby,
    Both,
}
impl TvLink {
    pub const ALL: [Self; 3] = [Self::Independent, Self::Standby, Self::Both];
    pub fn name(self) -> &'static str {
        match self {
            Self::Standby => "standby",
            Self::Both => "both",
            Self::Independent => "independent",
        }
    }
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == name)
    }
    pub fn parse(name: &str) -> Result<Self> {
        Self::named(name)
            .filter(|v| *v != Self::Independent)
            .ok_or("Use --tv-link standby or --tv-link both.".into())
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Standby => "TV off puts the Denon in standby.",
            Self::Both => "The Denon follows TV power on and off.",
            Self::Independent => "TV and Denon power are independent.",
        }
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Fault {
    #[default]
    Normal,
    Slow,
    Offline,
    Stale,
    Stuck,
}
impl Fault {
    pub const ALL: [Self; 5] = [
        Self::Normal,
        Self::Slow,
        Self::Offline,
        Self::Stale,
        Self::Stuck,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Slow => "slow",
            Self::Offline => "lost",
            Self::Stale => "stale",
            Self::Stuck => "stuck",
        }
    }
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == name)
    }
}

#[derive(Clone, Debug)]
pub struct Physical {
    pub on: bool,
    pub tv_on: bool,
    pub input: String,
    pub db: f64,
    pub muted: bool,
    pub sound: String,
    pub compression: Compression,
    pub dynamic_volume: DynamicVolume,
    pub dynamic_eq: bool,
    pub loudness: bool,
    pub link: TvLink,
    pub outlets: BTreeMap<String, bool>,
    pub test_id: String,
    pub test: Fault,
    pub tv_source: TvSource,
}
#[derive(Clone, Debug)]
pub struct Equipment {
    pub player: Player,
    pub routes: Routes,
    pub link: TvLink,
    pub linked_change: bool,
    pub reports: bool,
    pub service: bool,
    pub fault: Fault,
    pub slot: usize,
    pub tv: Power,
    pub tv_source: TvSource,
    pub outlets: Vec<Power>,
    pub avr: avr::Reading,
    pub floor: f64,
    pub db: f64,
    pub muted: bool,
    pub level_due: u64,
    pub drop_next: bool,
    pending: Option<Pending>,
}
fn test_outlet(cfg: &Config) -> usize {
    cfg.plan
        .before_power_change
        .last()
        .or_else(|| {
            cfg.targets[0]
                .switches
                .before
                .iter()
                .rev()
                .find(|t| t.required && !t.on)
        })
        .map_or(0, |t| t.slot)
}
fn avr_power(on: bool) -> AvrPower {
    if on { AvrPower::On } else { AvrPower::Standby }
}
impl Equipment {
    pub fn new(cfg: &Config, link: TvLink, fixed: bool, existing: Option<&Physical>) -> Self {
        let mut me = Self {
            player: Player::new(fixed),
            routes: cfg.routes(),
            link,
            linked_change: false,
            reports: true,
            service: true,
            fault: Fault::Normal,
            slot: test_outlet(cfg),
            tv: Power::Off,
            tv_source: TvSource::default(),
            outlets: vec![Power::Off; cfg.switches().len()],
            avr: avr::Reading {
                signal: Some(avr::Signal::default()),
                ..Default::default()
            },
            floor: cfg.min_db,
            db: (-32.0_f64).clamp(cfg.min_db, cfg.max_db),
            muted: false,
            level_due: 0,
            drop_next: false,
            pending: None,
        };
        let signal = me.avr.signal.get_or_insert_default();
        if let Some(saved) = existing {
            me.link = saved.link;
            me.tv = on(saved.tv_on);
            me.tv_source = saved.tv_source.clone();
            me.avr.zone.power = avr_power(saved.on);
            me.avr.zone.mode = saved.sound.clone();
            me.db = saved.db;
            me.muted = saved.muted;
            signal.dynamic_eq = Some(saved.dynamic_eq);
            signal.dynamic_volume = Some(saved.dynamic_volume);
            signal.compression = Some(saved.compression);
            signal.loudness = Some(saved.loudness);
            me.choose_input(&saved.input);
            for (i, role) in cfg.switches().iter().enumerate() {
                if saved.outlets.get(&role.id) == Some(&true) {
                    me.outlets[i] = Power::On;
                }
                if role.id == saved.test_id {
                    me.set_fault(saved.test, i);
                }
            }
        } else {
            let t = &cfg.targets[cfg.initial];
            me.tv = on(t.tv == Power::On);
            me.tv_source.input = t.tv_input.clone();
            for item in t.switches.before.iter().chain(&t.switches.after_route) {
                me.outlets[item.slot] = on(item.on);
            }
            me.avr.zone.power = avr_power(t.receiver == Power::On);
            me.avr.zone.mode = "Auto".into();
            signal.dynamic_eq = Some(true);
            signal.dynamic_volume = Some(DynamicVolume::Off);
            me.choose_input(if t.input.is_empty() { "AUX1" } else { &t.input });
        }
        me
    }
    pub fn snapshot(&self, cfg: &Config) -> Physical {
        let z = &self.avr.zone;
        let signal = self.avr.signal.as_ref();
        Physical {
            on: z.power == AvrPower::On,
            tv_on: self.tv == Power::On,
            input: z.input.clone(),
            db: self.db,
            muted: self.muted,
            sound: z.mode.clone(),
            compression: signal
                .and_then(|s| s.compression)
                .unwrap_or(Compression::Off),
            dynamic_volume: signal
                .and_then(|s| s.dynamic_volume)
                .unwrap_or(DynamicVolume::Off),
            dynamic_eq: signal.and_then(|s| s.dynamic_eq).unwrap_or(true),
            loudness: signal.and_then(|s| s.loudness).unwrap_or(true),
            link: self.link,
            outlets: cfg
                .switches()
                .iter()
                .zip(&self.outlets)
                .map(|(r, p)| (r.id.clone(), *p == Power::On))
                .collect(),
            test_id: cfg
                .switches()
                .get(self.slot)
                .filter(|_| self.fault != Fault::Normal)
                .map(|r| r.id.clone())
                .unwrap_or_default(),
            test: self.fault,
            tv_source: self.tv_source.clone(),
        }
    }
    pub fn reconfigure(&mut self, old: &Config, next: &Config) {
        // A role can move to a different slot. Never deliver a delayed
        // write to a different role occupying its previous slot.
        if let Some(write) = &mut self.pending
            && write.command.device == Device::Outlet
        {
            let role = old.switches().get(usize::from(write.command.slot));
            let slot = role.and_then(|role| next.switches().iter().position(|r| r.id == role.id));
            if let Some(slot) = slot.and_then(|i| u8::try_from(i).ok()) {
                write.command.slot = slot;
            } else {
                self.pending = None;
            }
        }
        let mut outlets = Vec::with_capacity(next.switches().len());
        for role in next.switches() {
            let previous = old.switches().iter().position(|r| r.id == role.id);
            let state = previous
                .and_then(|i| self.outlets.get(i))
                .copied()
                .unwrap_or(Power::Off);
            outlets.push(state);
        }
        self.outlets = outlets;
        self.routes = next.routes();
        self.floor = next.min_db;
        self.fault = Fault::Normal;
        self.slot = test_outlet(next);
    }
    pub fn remote_input(&mut self, now: u64, log: &mut Log) {
        if self.avr.zone.power != AvrPower::On {
            return;
        }
        let input = self
            .routes
            .next(route_key(&self.avr.zone.input))
            .to_string();
        if input.is_empty() || input == self.avr.zone.input {
            return;
        }
        self.choose_input(&input);
        self.player.remote_input(now.saturating_add(125));
        log.line(
            now,
            format!("Remote changed Denon input to {}", public_route(&input)),
        );
    }
    fn choose_input(&mut self, input: &str) {
        input.clone_into(&mut self.avr.zone.input);
        let s = self.avr.signal.get_or_insert_default();
        let (codec, _, _) = player::sample(self.routes.lookup(route_key(input)));
        codec.clone_into(&mut s.codec);
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.command.device == Device::Audio)
        {
            self.pending = None;
        }
        if Input::from_source(input) == Some(Input::Bluetooth) {
            s.compression = None;
            s.loudness = None;
        } else if s.compression.is_none() {
            s.compression = Some(Compression::Off);
            s.loudness = Some(true);
        }
    }
    fn apply_audio(&mut self, setting: Avr) {
        let s = self.avr.signal.get_or_insert_default();
        match setting {
            Avr::SoundMode(v) => self.avr.zone.mode = v.label().into(),
            Avr::Compression(v) => s.compression = Some(v),
            Avr::DynamicVolume(v) => s.dynamic_volume = Some(v),
            Avr::SetDynamicEq(v) => s.dynamic_eq = Some(v),
            Avr::SetLoudness(v) => s.loudness = Some(v),
            _ => {}
        }
    }
    pub fn set_fault(&mut self, fault: Fault, slot: usize) {
        if slot >= self.outlets.len() {
            return;
        }
        self.slot = slot;
        self.fault = fault;
        if fault == Fault::Stuck {
            self.outlets[slot] = Power::On;
        }
    }
    pub fn test_label(&self, cfg: &Config) -> String {
        cfg.switches()
            .get(self.slot)
            .map(|s| format!("{} {}", s.label, self.fault.name()))
            .unwrap_or_default()
    }
    pub fn set_level(&mut self, cmd: Avr, now: u64, log: &mut Log) {
        match cmd {
            Avr::SetVolume(db) => {
                log.volume(now, self.db, db, "room model");
                self.db = db;
            }
            Avr::SetMute(muted) => {
                self.muted = muted;
                log.mute(now, muted, "room model");
            }
            _ => return,
        }
        let delay = if self.drop_next {
            confirmed_volume::TIMEOUT_MS
        } else {
            125
        };
        self.level_due = now.saturating_add(delay);
        self.drop_next = false;
    }
    pub fn drop_level_reply(&mut self, now: u64, log: &mut Log) {
        self.drop_next = true;
        log.line(now, "The next volume or mute reply will be lost.");
    }
    pub fn remote_quieter(&mut self, now: u64, log: &mut Log) {
        if self.avr.zone.power != AvrPower::On {
            return;
        }
        self.db = self.floor.max(self.db - 2.);
        self.level_due = now;
        log.line(
            now,
            format!("Remote changed Denon volume to {:.1} dB", self.db),
        );
    }
    pub fn read(&mut self, seen: &mut State, now: u64) {
        self.complete(now);
        let active = self.avr.zone.power == AvrPower::On;
        if !active {
            self.player.standby();
        }
        if active && now >= self.level_due {
            self.avr.zone.db = Some(self.db);
            self.avr.zone.muted = Some(self.muted);
        }
        seen.receiver.record(
            if self.reports {
                on(active)
            } else {
                Power::Unknown
            },
            now,
            now,
        );
        seen.tv.record(self.tv, now, now);
        if self.tv == Power::On {
            seen.tv_source.record_ref(&self.tv_source, now, now);
        } else {
            seen.tv_source.record(TvSource::default(), now, now);
        }
        if self.reports && active {
            seen.input.record_ref(&self.avr.zone.input, now, now);
            if let Some(signal) = &self.avr.signal {
                seen.codec.record_ref(&signal.codec, now, now);
            } else {
                seen.codec.record(String::new(), now, now);
            }
        } else {
            seen.input.record(String::new(), now, now);
            seen.codec.record(String::new(), now, now);
        }
        seen.switches.resize(self.outlets.len(), Reading::default());
        for (slot, &state) in self.outlets.iter().enumerate() {
            if self.service && slot == self.slot && self.fault == Fault::Stale {
                continue;
            }
            let lost = !self.service || (slot == self.slot && self.fault == Fault::Offline);
            seen.switches[slot].record(if lost { Power::Unknown } else { state }, now, now);
        }
    }
}
