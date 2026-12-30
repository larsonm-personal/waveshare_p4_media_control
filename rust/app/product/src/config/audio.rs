//! Receiver goals for a scene. A field can appear once and its type
//! determines the only command it can generate. The policy crate supplies
//! application order and chooses a codec branch after routing.
use crate::prelude::*;
use avr_control::{Command, Compression, DynamicVolume, SoundMode};
use puck_policy::{documents::CodecCondition, scene::AudioSetting};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioTargets {
    pub mode: Option<SoundMode>,
    pub loudness: Option<bool>,
    pub compression: Option<Compression>,
    pub dynamic_eq: Option<bool>,
    pub dynamic_volume: Option<DynamicVolume>,
}

impl AudioTargets {
    pub(super) fn read(scene: usize, audio: &Json) -> Result<Self> {
        let mut targets = Self::default();
        for setting in AudioSetting::ALL {
            let key = setting.key();
            let Some(value) = audio.get(key) else {
                continue;
            };
            match Command::setting(key, value.text()) {
                Some(Command::SoundMode(mode)) => targets.mode = Some(mode),
                Some(Command::SetLoudness(on)) => targets.loudness = Some(on),
                Some(Command::Compression(level)) => targets.compression = Some(level),
                Some(Command::SetDynamicEq(on)) => targets.dynamic_eq = Some(on),
                Some(Command::DynamicVolume(level)) => targets.dynamic_volume = Some(level),
                _ => return Err(format!("Invalid scenes[{scene}].audio.{key}")),
            }
        }
        Ok(targets)
    }

    pub fn command(&self, setting: AudioSetting) -> Option<Command> {
        match setting {
            AudioSetting::Mode => self.mode.map(Command::SoundMode),
            AudioSetting::Loudness => self.loudness.map(Command::SetLoudness),
            AudioSetting::Compression => self.compression.map(Command::Compression),
            AudioSetting::DynamicEq => self.dynamic_eq.map(Command::SetDynamicEq),
            AudioSetting::DynamicVolume => self.dynamic_volume.map(Command::DynamicVolume),
        }
    }

    pub fn commands(&self) -> impl Iterator<Item = (AudioSetting, Command)> {
        AudioSetting::ALL
            .into_iter()
            .filter_map(|setting| Some((setting, self.command(setting)?)))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodecRule {
    pub equals: String,
    pub then_level: Option<Compression>,
    pub else_level: Option<Compression>,
    pub skip: bool,
}

impl CodecRule {
    pub(super) fn read(scene: usize, rule: CodecCondition) -> Result<Self> {
        let level = |branch: &str, name: Option<String>| {
            let Some(value) = name else { return Ok(None) };
            Compression::named(&value)
                .map(Some)
                .ok_or_else(|| format!("Invalid compression at scenes[{scene}].rules[0].{branch}"))
        };
        Ok(Self {
            equals: rule.equals,
            then_level: level("then", rule.then_level)?,
            else_level: level("else", rule.else_level)?,
            skip: rule.skip_unknown,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_order_is_independent_of_input_order() {
        let properties = json!({
            "dynamic-volume": "Medium", "mode": "Stereo", "dynamic-eq": "off",
            "compression": "Low", "loudness": "on"
        });
        let targets = AudioTargets::read(2, &properties).unwrap();
        assert_eq!(
            targets.commands().collect::<Vec<_>>(),
            [
                (AudioSetting::Mode, Command::SoundMode(SoundMode::Stereo)),
                (AudioSetting::Loudness, Command::SetLoudness(true)),
                (
                    AudioSetting::Compression,
                    Command::Compression(Compression::Low)
                ),
                (AudioSetting::DynamicEq, Command::SetDynamicEq(false)),
                (
                    AudioSetting::DynamicVolume,
                    Command::DynamicVolume(DynamicVolume::Medium)
                ),
            ]
        );
        assert!(AudioTargets::read(2, &json!({"mode": "Low"})).is_err());
        assert_eq!(AudioTargets::default().commands().count(), 0);
    }
}
