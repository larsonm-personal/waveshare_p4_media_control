//! Owned receiver observations. No XML, sockets or clocks.
use crate::{Command, Compression, DynamicVolume, Power};
use alloc::{string::String, vec::Vec};

#[derive(Debug, Clone, Default)]
pub struct InputInfo {
    pub source: String,
    pub label: String,
    pub visible: Option<bool>,
    pub factory_name: String,
    pub hdmi_port: Option<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    pub power: Power,
    pub input: String,
    pub db: Option<f64>,
    pub muted: Option<bool>,
    pub mode: String,
}
impl Default for Zone {
    fn default() -> Self {
        Self {
            power: Power::Standby,
            input: String::new(),
            db: None,
            muted: None,
            mode: String::new(),
        }
    }
}
impl Zone {
    pub fn view(&self) -> crate::Zone<'_> {
        crate::Zone {
            power: self.power,
            input: &self.input,
            volume_db: self.db,
            muted: self.muted,
            mode: &self.mode,
        }
    }
    pub fn same_source(&self, other: &Zone) -> bool {
        self.view().same_signal_source(other.view())
    }
    pub fn same_control_state(&self, other: &Zone) -> bool {
        self.view().same_control_state(other.view())
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Signal {
    pub codec: String,
    pub sample_rate: String,
    pub hdmi_in: String,
    pub hdr_in: String,
    pub hdmi_out: String,
    pub hdr_out: String,
    pub channels: Vec<String>,
    pub compression: Option<Compression>,
    pub loudness: Option<bool>,
    pub dynamic_volume: Option<DynamicVolume>,
    pub dynamic_eq: Option<bool>,
}
impl Signal {
    pub fn view(&self) -> crate::Signal<'_> {
        crate::Signal {
            codec: &self.codec,
            compression: self.compression,
            dynamic_volume: self.dynamic_volume,
            loudness: self.loudness,
            dynamic_eq: self.dynamic_eq,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Reading {
    pub zone: Zone,
    pub signal: Option<Signal>,
}
impl Reading {
    pub fn view(&self) -> crate::Reading<'_> {
        crate::Reading {
            zone: self.zone.view(),
            signal: self.signal.as_ref().map(Signal::view),
        }
    }
    pub fn matches(&self, command: Command) -> Option<bool> {
        self.view().matches(command)
    }
    pub fn compression_block(&self, level: Option<Compression>) -> Option<&'static str> {
        self.view().compression_block(level)
    }
}

/// A lost reply is distinct from a write skipped before dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendResult {
    Skipped,
    Acknowledged,
    Uncertain,
}

/// One absolute level change authorized against an earlier zone snapshot.
#[derive(Debug)]
pub struct VolumeWrite {
    pub before: Zone,
    pub db: f64,
    pub deadline: u64,
}
/// Readback for either a poll or a guarded write.
pub struct VolumeReply {
    pub zone: Option<Zone>,
    pub write: Option<SendResult>,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn view_reuses_the_signal_and_zone_text() {
        let reading = Reading {
            zone: Zone {
                power: Power::On,
                input: "BD".into(),
                db: Some(-41.5),
                ..Default::default()
            },
            signal: Some(Signal {
                codec: "Dolby Digital".into(),
                ..Default::default()
            }),
        };
        let view = reading.view();
        assert!(core::ptr::eq(view.zone.input, reading.zone.input.as_str()));
        assert!(core::ptr::eq(
            view.signal.unwrap().codec,
            reading.signal.as_ref().unwrap().codec.as_str()
        ));
        assert_eq!(reading.matches(Command::SetVolume(-41.5)), Some(true));
    }
}
