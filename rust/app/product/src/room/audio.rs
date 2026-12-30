use super::{Snapshot, State, on, power, route_key};
use crate::config::{AudioTargets, CodecRule};
use media_clients::denon::{Command as Avr, Compression, Reading as Receiver};
use puck_policy::scene::*;

pub fn half_db(db: f64) -> Option<i32> {
    let x = db * 2.;
    ((-160.0..=36.0).contains(&x) && x == f64::from(x as i32)).then_some(x as i32)
}
pub fn valid_reading(r: &Receiver) -> bool {
    valid_fields(&r.view())
}
fn valid_fields(r: &avr_control::Reading<'_>) -> bool {
    let valid = |s: &str| s.len() <= 256 && !s.contains('\0');
    r.zone.volume_db.is_none_or(|v| half_db(v).is_some())
        && valid(r.zone.input)
        && valid(r.zone.mode)
        && r.signal.as_ref().is_none_or(|s| valid(s.codec))
}
fn current_audio_source(s: &State, r: &avr_control::Reading<'_>, now: u64) -> bool {
    valid_fields(r)
        && s.receiver.at(now) == Power::On
        && s.input.time.at_least(s.receiver.since())
        && s.input.time.fresh(now, MAX_AGE)
        && r.zone.can_read_signal()
        && route_key(r.zone.input) == route_key(s.input.text(now))
}
pub fn audio_value(value: Avr) -> &'static str {
    match value {
        Avr::SoundMode(v) => v.label(),
        Avr::Compression(v) => v.label(),
        Avr::DynamicVolume(v) => v.label(),
        Avr::SetDynamicEq(v) | Avr::SetLoudness(v) => power(on(v)),
        _ => "",
    }
}
pub fn audio_reading(value: Avr, r: &Receiver) -> &str {
    if matches!(value, Avr::SoundMode(_)) {
        return &r.zone.mode;
    }
    let Some(s) = r.signal.as_ref() else {
        return "unknown";
    };
    match value {
        Avr::Compression(_) => s.compression.map(Avr::Compression),
        Avr::DynamicVolume(_) => s.dynamic_volume.map(Avr::DynamicVolume),
        Avr::SetDynamicEq(_) => s.dynamic_eq.map(Avr::SetDynamicEq),
        Avr::SetLoudness(_) => s.loudness.map(Avr::SetLoudness),
        _ => None,
    }
    .map_or("unknown", audio_value)
}
pub fn setting_for(cmd: Avr) -> Option<AudioSetting> {
    match cmd {
        Avr::SoundMode(_) => Some(AudioSetting::Mode),
        Avr::SetLoudness(_) => Some(AudioSetting::Loudness),
        Avr::Compression(_) => Some(AudioSetting::Compression),
        Avr::SetDynamicEq(_) => Some(AudioSetting::DynamicEq),
        Avr::DynamicVolume(_) => Some(AudioSetting::DynamicVolume),
        _ => None,
    }
}

pub fn audio_key(cmd: Avr) -> &'static str {
    setting_for(cmd).map_or("", AudioSetting::key)
}

pub struct CodecChoice<'a> {
    pub observed: &'a str,
    pub matches: Option<bool>,
    pub level: Option<Compression>,
    skip: bool,
}
impl<'a> CodecChoice<'a> {
    pub fn new(rule: &CodecRule, branch: Branch, codec: &'a str) -> Self {
        let matches = match branch {
            Branch::Then => Some(true),
            Branch::Else => Some(false),
            _ => None,
        };
        Self {
            observed: if matches.is_some() { codec } else { "" },
            matches,
            skip: rule.skip,
            level: matches.and_then(|yes| {
                if yes {
                    rule.then_level
                } else {
                    rule.else_level
                }
            }),
        }
    }
    pub fn describe(&self) -> String {
        let Some(yes) = self.matches else {
            return if self.skip {
                "unknown -> skip"
            } else {
                "unknown -> fail"
            }
            .into();
        };
        let branch = if yes { "then" } else { "else" };
        if let Some(level) = self.level {
            format!(
                "{branch} -> compression {}",
                audio_value(Avr::Compression(level))
            )
        } else {
            format!("{branch} -> no change")
        }
    }
    pub fn apply(&self, audio: &mut AudioTargets) {
        if let Some(level) = self.level {
            audio.compression = Some(level);
        }
    }
}
impl Snapshot<'_> {
    pub(super) fn facts<'a>(
        &'a self,
        r: &avr_control::Reading<'_>,
        out: &'a mut [Choice; 7],
    ) -> AudioFacts<'a> {
        let codec = self.state.codec.text(self.now);
        let rule = self.target.codec.as_ref().map(|rule| Rule {
            expected: &rule.equals,
            observed: if r.signal.as_ref().is_some_and(|s| s.codec == codec) {
                codec
            } else {
                ""
            },
            stamp: self.state.codec.time,
            skip_unknown: rule.skip,
        });
        let mut n = 0;
        // Five fixed settings plus at most two alternatives from one rule.
        let mut add = |setting, value, branch| {
            out[n] = Choice {
                priority: setting as u8,
                setting,
                matched: r.matches(value),
                branch,
            };
            n += 1;
        };
        for (setting, value) in self.target.audio.commands() {
            add(setting, value, Branch::None);
        }
        if let Some(rule) = &self.target.codec {
            if let Some(v) = rule.then_level {
                add(AudioSetting::Compression, Avr::Compression(v), Branch::Then);
            }
            if let Some(v) = rule.else_level {
                add(AudioSetting::Compression, Avr::Compression(v), Branch::Else);
            }
        }
        AudioFacts {
            source_current: current_audio_source(self.state, r, self.now),
            rule,
            choices: &out[..n],
            selected: None,
        }
    }
    pub fn compare(&self, r: &Receiver) -> Comparison {
        let mut choices = [Choice::default(); 7];
        let facts = self.facts(&r.view(), &mut choices);
        compare(
            self.plan(self.cfg.linked_tv).expect("validated timing"),
            &self.seen(),
            &facts,
            self.now,
        )
    }
}
