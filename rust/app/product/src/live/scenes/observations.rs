//! Preserve the start time of each read. A delayed response can outlive
//! the input it sampled and must never make an old codec look current.
use crate::{config::Config, prelude::*, room::*};
use avr_control::{Power as AvrPower, Reading as Receiver};
use puck_policy::{
    assistant::Observation,
    scene::{Links, MAX_AGE, PORTS},
};
use std::collections::BTreeMap;

pub fn reported_power(device: &Json) -> Power {
    device["on"].as_bool().map_or(Power::Unknown, on)
}
/// Only the television's own input table can identify a physical port.
pub fn tv_source(tv: &Json) -> TvSource {
    if !tv["on"].enabled() || tv["stale"].enabled() {
        return TvSource::default();
    }
    let input = tv["input_id"].string();
    TvSource {
        app: input.is_empty() && !tv["app_id"].text().is_empty(),
        input,
    }
}

#[derive(Default)]
pub struct SwitchFeedback {
    latest: BTreeMap<String, Reading<Power>>,
    source: u64,
    received: u64,
}
impl SwitchFeedback {
    pub fn accept(
        &mut self,
        cfg: &Config,
        samples: &[Observation],
        source: u64,
        now: u64,
    ) -> Vec<Power> {
        self.latest.clear();
        if source == 0
            || samples.len() > PORTS
            || samples.iter().any(|s| {
                s.source != source
                    || s.started > s.received
                    || s.received > now
                    || s.slot as usize >= PORTS
            })
            || samples.windows(2).any(|pair| pair[0].slot >= pair[1].slot)
        {
            return Vec::new();
        }
        let Some(latest) = samples.iter().map(|s| s.received).max() else {
            return Vec::new();
        };
        if (source, latest) < (self.source, self.received) {
            return vec![Power::Unknown; samples.len()];
        }
        self.source = source;
        self.received = latest;
        samples
            .iter()
            .map(|s| {
                let power = s.current(source, now);
                if power != Power::Unknown
                    && let Some(role) = cfg.switches().get(s.slot as usize)
                {
                    self.latest
                        .entry(role.id.clone())
                        .or_default()
                        .record(power, s.started, now);
                }
                power
            })
            .collect()
    }
    /// Rebind by role after installation. Never advance a timestamp on a redraw.
    pub fn bind(&self, state: &mut State, cfg: &Config) {
        state.switches.clear();
        if !self.latest.is_empty() {
            state.switches.extend(
                cfg.switches()
                    .iter()
                    .map(|r| self.latest.get(&r.id).cloned().unwrap_or_default()),
            );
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
        tv: &Json,
        outlets: &State,
        count: usize,
        now: u64,
    ) {
        let time = stamp(self.tv, now);
        record(&mut state.tv, reported_power(tv), time, now);
        if let Some(at) = time {
            state.tv_source.record(tv_source(tv), at, now);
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
    use media_clients::denon::{Reading as Sample, Signal, Zone};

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
