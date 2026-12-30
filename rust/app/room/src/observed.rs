use avr_control::Input;
use puck_config::{Config, SceneTarget, roles::Target};
use puck_dial::model::{Playback, Scene};
use puck_policy::scene::*;

/// Timestamp the start of the read for ordering. Stability begins on
/// receipt so a delayed response cannot shorten a protective wait.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading<T> {
    data: T,
    pub time: Sample,
}
impl<T: Default + PartialEq> Reading<T> {
    fn accept(&mut self, changed: bool, stamp: u64, now: u64) -> bool {
        if stamp > now || now - stamp >= MAX_AGE || self.time.started.is_some_and(|at| stamp <= at)
        {
            return false;
        }
        if changed || !self.time.fresh(now, MAX_AGE) {
            self.time.stable = now;
        }
        self.time.started = Some(stamp);
        true
    }
    pub fn record(&mut self, value: T, stamp: u64, now: u64) -> bool {
        if !self.accept(self.data != value, stamp, now) {
            return false;
        }
        self.data = value;
        true
    }
    /// The producer retains a current sample. Only copy it when it differs
    /// and the read passes the same ordering test as an owned value.
    pub fn record_ref(&mut self, value: &T, stamp: u64, now: u64)
    where
        T: Clone,
    {
        let changed = &self.data != value;
        if self.accept(changed, stamp, now) && changed {
            self.data.clone_from(value);
        }
    }
    pub fn get(&self, now: u64) -> Option<&T> {
        self.time.fresh(now, MAX_AGE).then_some(&self.data)
    }
    pub fn at(&self, now: u64) -> T
    where
        T: Clone,
    {
        self.get(now).cloned().unwrap_or_default()
    }
    pub fn expired(&self, now: u64) -> bool {
        self.time
            .started
            .is_some_and(|stamp| now.saturating_sub(stamp) >= MAX_AGE)
    }
    pub fn since(&self) -> u64 {
        self.time.stable
    }
    pub fn predates(&self, when: u64) -> bool {
        !self.time.at_least(when)
    }
    pub fn discard_before(&mut self, when: u64) {
        if self.predates(when) {
            *self = Self::default();
        }
    }
}
impl Reading<String> {
    /// Polls often return the same input or codec for hours. Keep the string
    /// and its original stability time while accepting newer read timestamps.
    pub fn record_text(&mut self, value: &str, stamp: Option<u64>, now: u64) {
        let Some(stamp) = stamp.filter(|_| !value.is_empty()) else {
            self.data.clear();
            self.time = Sample::default();
            return;
        };
        let changed = self.data != value;
        if self.accept(changed, stamp, now) && changed {
            value.clone_into(&mut self.data);
        }
    }
    pub fn text(&self, now: u64) -> &str {
        self.get(now).map_or("", String::as_str)
    }
}
impl Reading<Power> {
    pub fn observed(&self, now: u64) -> Observed {
        Observed {
            value: self.at(now),
            time: self.time,
        }
    }
}
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct TvSource {
    pub input: String,
    pub app: bool,
}
impl TvSource {
    pub fn issue(&self) -> &'static str {
        if self.app {
            "TV app active"
        } else if self.input.is_empty() {
            "TV input unknown"
        } else {
            "TV input differs"
        }
    }
}
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct State {
    pub receiver: Reading<Power>,
    pub tv: Reading<Power>,
    pub input: Reading<String>,
    pub codec: Reading<String>,
    pub switches: Vec<Reading<Power>>,
    pub tv_source: Reading<TvSource>,
}
impl State {
    pub fn active_tv_source(&self, now: u64) -> &TvSource {
        static EMPTY: TvSource = TvSource {
            input: String::new(),
            app: false,
        };
        if self.tv.at(now) == Power::On && self.tv_source.since() >= self.tv.since() {
            self.tv_source.get(now).unwrap_or(&EMPTY)
        } else {
            &EMPTY
        }
    }
    pub fn outlet(&self, slot: usize) -> &Reading<Power> {
        static MISSING: Reading<Power> = Reading {
            data: Power::Unknown,
            time: Sample {
                started: None,
                stable: 0,
            },
        };
        self.switches.get(slot).unwrap_or(&MISSING)
    }
    pub fn discard_before(&mut self, when: u64) {
        self.receiver.discard_before(when);
        self.tv.discard_before(when);
        self.tv_source.discard_before(when);
        self.input.discard_before(when);
        self.codec.discard_before(when);
        for r in &mut self.switches {
            r.discard_before(when);
        }
    }
}

pub fn on(value: bool) -> Power {
    value.into()
}
pub fn power(value: Power) -> &'static str {
    match value {
        Power::On => "on",
        Power::Off => "off",
        Power::Unknown => "unknown",
    }
}
pub use puck_config::wheel::route_key;
pub fn public_route(input: &str) -> &'static str {
    if input.is_empty() {
        "unknown"
    } else {
        Input::from_source(input).map_or("custom input", |id| id.label())
    }
}

#[derive(Clone, Default, Debug)]
pub struct PlayerReport {
    pub source: Scene,
    pub stamp: u64,
    pub clock: Playback,
    pub audio: String,
    pub video: String,
    pub title: String,
}
impl PlayerReport {
    pub fn current(&self, expected: Scene, state: &State, now: u64) -> bool {
        self.source != Scene::Off
            && self.source == expected
            && self.stamp >= state.input.since()
            && self.stamp >= state.receiver.since()
            && self.stamp <= now
            && now - self.stamp < MAX_AGE
    }
}

pub use puck_policy::routing::Routes;

pub struct Snapshot<'a> {
    pub cfg: &'a Config,
    pub target: &'a SceneTarget,
    pub state: &'a State,
    pub now: u64,
}
pub(super) fn valid_tasks(stage: Stage, items: &[Target]) -> bool {
    items.len() <= PORTS
        && items.iter().all(|target| {
            target.slot < PORTS
                && u16::try_from(target.group).is_ok()
                && (stage != Stage::Guard
                    || (!target.on && target.required && target.receiver_on_ms == 0))
        })
}

impl Snapshot<'_> {
    pub fn plan(&self, linked: bool) -> Option<Plan> {
        let t = self.target;
        for stage in [Stage::Entry, Stage::After, Stage::Guard] {
            if !valid_tasks(stage, self.list(stage)) {
                return None;
            }
        }
        Some(Plan {
            receiver: t.receiver,
            tv: t.tv,
            check_input: !t.input.is_empty(),
            check_port: !t.tv_input.is_empty(),
            linked,
            lead: self.cfg.plan.off_lead_ms.into(),
            limits: Limits::new(self.cfg.timeout, self.cfg.max_attempts)?,
            settings: t.audio.commands().count() as u32 + if t.codec.is_some() { 2 } else { 0 },
        })
    }
    fn list(&self, stage: Stage) -> &[Target] {
        match stage {
            Stage::Entry => &self.target.switches.before,
            Stage::After => &self.target.switches.after_route,
            Stage::Guard => &self.cfg.plan.before_power_change,
        }
    }
}
impl World for Snapshot<'_> {
    fn tasks(&self, stage: Stage) -> impl Iterator<Item = Task> + Clone {
        self.list(stage).iter().map(|t| Task {
            outlet: OutletCommand {
                slot: t.slot as u8,
                on: t.on,
                optional: !t.required,
                group: t.group as u16,
            },
            settle: t.receiver_on_ms.into(),
        })
    }
    fn outlet(&self, slot: u8) -> Observed {
        self.state.outlet(slot as usize).observed(self.now)
    }
    fn seen(&self) -> Readings<'_> {
        let s = self.state;
        let t = self.target;
        let now = self.now;
        Readings {
            receiver: s.receiver.observed(now),
            tv: s.tv.observed(now),
            input_time: s.input.time,
            tv_time: s.tv_source.time,
            input: route_key(s.input.text(now)),
            tv_port: s.tv_source.get(now).map_or("", |v| &v.input),
            target_input: route_key(&t.input),
            target_port: &t.tv_input,
        }
    }
}
