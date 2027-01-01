//! Preserve the start time of each read. A delayed response can outlive
//! the input it sampled and must never make an old codec look current.
use crate::live::TvReading;
use avr_control::{Power as AvrPower, Reading as Receiver};
use puck_config::Config;
use puck_policy::{
    assistant::Observation,
    scene::{Links, MAX_AGE, PORTS},
};
use puck_room::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Outlet {
    reading: Reading<Power>,
    seen: bool,
}

#[derive(Default)]
pub struct SwitchFeedback {
    latest: BTreeMap<String, Outlet>,
    source: u64,
    received: u64,
}

impl SwitchFeedback {
    /// The board uses these same observations for scene decisions and
    /// direct switches. A rejected batch must revoke both paths.
    pub fn accept(&mut self, cfg: &Config, samples: &mut [Observation], source: u64, now: u64) {
        let latest = samples.iter().map(|s| s.received).max().unwrap_or_default();
        if source == 0
            || samples.is_empty()
            || samples.len() > PORTS
            || (source, latest) < (self.source, self.received)
            || samples.iter().any(|s| {
                s.source != source
                    || s.started > s.received
                    || s.received > now
                    || s.slot as usize >= PORTS
            })
            || samples.windows(2).any(|pair| pair[0].slot >= pair[1].slot)
        {
            self.latest.clear();
            for sample in samples {
                sample.power = Power::Unknown;
            }
            return;
        }
        if source != self.source {
            self.latest.clear();
        }
        self.source = source;
        self.received = latest;
        for slot in self.latest.values_mut() {
            slot.seen = false;
        }
        for sample in samples {
            sample.power = sample.current(source, now);
            let Some(role) = cfg.switches().get(sample.slot as usize) else {
                sample.power = Power::Unknown;
                continue;
            };
            if sample.power == Power::Unknown {
                continue;
            }
            let tracked = match self.latest.get_mut(&role.id) {
                Some(existing) => existing,
                None => self.latest.entry(role.id.clone()).or_default(),
            };
            let reading = &mut tracked.reading;
            // A targeted read can repeat untouched slots in its snapshot.
            let repeated =
                reading.time.started == Some(sample.started) && reading.at(now) == sample.power;
            tracked.seen = repeated || reading.record(sample.power, sample.started, now);
            if !tracked.seen {
                sample.power = Power::Unknown;
            }
        }
        self.latest.retain(|_, value| value.seen);
    }
    /// Rebind by role after installation. Never advance a timestamp on a redraw.
    pub fn bind(&self, state: &mut State, cfg: &Config) {
        state.switches.clear();
        if self.latest.is_empty() {
            return;
        }
        for role in cfg.switches() {
            let reading = self
                .latest
                .get(&role.id)
                .map(|slot| slot.reading.clone())
                .unwrap_or_default();
            state.switches.push(reading);
        }
    }
}

fn stamp(started: u64, now: u64) -> Option<u64> {
    (started > 0 && started <= now && now - started < MAX_AGE).then_some(started)
}
fn record<T: Default + PartialEq>(reading: &mut Reading<T>, value: T, at: Option<u64>, now: u64) {
    if let Some(at) = at
        && value != T::default()
    {
        reading.record(value, at, now);
    } else {
        *reading = Reading::default();
    }
}

/// The board records connection and poll times together, before entering the display lock.
#[derive(Default)]
pub struct ScenePoll {
    pub sources: super::Sources,
    pub receiver: bool,
    pub television: bool,
    pub tv_power: bool,
    pub occupied: bool,
    pub switches: Vec<u8>,
    pub denon: u64,
    pub signal: u64,
    pub tv: u64,
}
impl ScenePoll {
    pub(super) fn links(&self) -> Links<'_> {
        Links {
            receiver: self.receiver,
            television: self.television,
            tv_power: self.tv_power,
            occupied: self.occupied,
            switches: &self.switches,
        }
    }
    pub(super) fn receiver(&self, state: &mut State, reading: &mut Receiver<'_>, now: u64) {
        let zone = stamp(self.denon, now);
        record(
            &mut state.receiver,
            on(reading.zone.power == AvrPower::On),
            zone,
            now,
        );
        state
            .input
            .record_text(route_key(reading.zone.input), zone, now);
        let signal = stamp(self.signal, now);
        if signal.is_none_or(|at| at < state.input.since() || at < state.receiver.since()) {
            reading.signal = None;
            state.codec = Reading::default();
            return;
        }
        let codec = reading.signal.map_or("", |s| s.codec);
        state.codec.record_text(codec, signal, now);
    }
    pub(super) fn devices(
        &self,
        state: &mut State,
        tv: TvReading<'_>,
        outlets: &State,
        count: usize,
        now: u64,
    ) {
        let time = stamp(self.tv, now);
        record(&mut state.tv, tv.on.map_or(Power::Unknown, on), time, now);
        if let Some(at) = time {
            state.tv_source.record(tv.source(), at, now);
        } else {
            state.tv_source = Default::default();
        }
        state.switches.resize(count, Default::default());
        for (i, slot) in state.switches.iter_mut().enumerate() {
            let current = outlets.outlet(i);
            record(slot, current.at(now), current.time.started, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use avr_control::owned::{Reading as Sample, Signal, Zone};

    fn sample() -> Sample {
        Sample {
            zone: Zone {
                power: AvrPower::On,
                input: "GAME".into(),
                ..Default::default()
            },
            signal: Some(Signal {
                codec: "PCM".into(),
                channels: vec!["FL".into(), "FR".into()],
                ..Default::default()
            }),
        }
    }

    #[test]
    fn a_delayed_codec_is_suppressed_without_mutating_the_device_sample() {
        let mut state = State::default();
        let mut sample = sample();
        let mut poll = ScenePoll {
            denon: 10,
            signal: 10,
            ..Default::default()
        };
        poll.receiver(&mut state, &mut sample.view(), 10);
        assert_eq!(state.codec.text(10), "PCM");
        sample.zone.input = "BD".into();
        poll.denon = 20;
        let mut view = sample.view();
        poll.receiver(&mut state, &mut view, 20);
        assert!(view.signal.is_none());
        assert!(state.codec.get(20).is_none());
        assert_eq!(sample.signal.as_ref().unwrap().channels.len(), 2);
        poll.signal = 20;
        let mut current = sample.view();
        poll.receiver(&mut state, &mut current, 21);
        assert_eq!(state.codec.text(21), "PCM");
        assert_eq!(current.signal.unwrap().codec, "PCM");
        assert_eq!(state.input.since(), 20);
    }

    #[test]
    fn same_input_keeps_its_stability_until_expiry_or_a_different_source() {
        let sample = sample();
        let mut state = State::default();
        for (at, now) in [(100, 100), (120, 120), (110, 125)] {
            let poll = ScenePoll {
                denon: at,
                signal: at,
                ..Default::default()
            };
            poll.receiver(&mut state, &mut sample.view(), now);
        }
        assert_eq!(state.input.since(), 100);
        assert_eq!(state.input.time.started, Some(120));
        assert_eq!(state.codec.since(), 100);
        let now = 120 + MAX_AGE;
        let poll = ScenePoll {
            denon: now,
            signal: 120,
            ..Default::default()
        };
        let mut view = sample.view();
        poll.receiver(&mut state, &mut view, now);
        assert!(view.signal.is_none());
        assert_eq!(state.input.since(), now);
        assert!(state.codec.get(now).is_none());
    }
}
