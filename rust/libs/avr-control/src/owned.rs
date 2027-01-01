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

/// One downward half-step for the receiver trial. Keep the absolute target
/// tied to the snapshot used for the final main-zone check.
#[derive(Debug)]
pub struct VolumeWrite {
    before: Zone,
    target_db: f64,
    pub deadline: u64,
}
impl VolumeWrite {
    pub fn down_half(before: Zone, deadline: u64) -> Option<Self> {
        let db = before.db?;
        if !before.view().can_read_signal()
            || before.muted != Some(false)
            || !(-79.5..=-0.5).contains(&db)
            || db % 0.5 != 0.0
        {
            return None;
        }
        Some(Self {
            before,
            target_db: db - 0.5,
            deadline,
        })
    }

    pub fn before(&self) -> &Zone {
        &self.before
    }

    pub fn target_db(&self) -> f64 {
        self.target_db
    }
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
    fn trial_can_only_lower_a_known_unmuted_level_by_one_half_step() {
        let zone = Zone {
            power: Power::On,
            input: "BD".into(),
            db: Some(-45.0),
            muted: Some(false),
            mode: "Stereo".into(),
        };
        for half in -159..=-1 {
            let db = f64::from(half) / 2.0;
            let mut sample = zone.clone();
            sample.db = Some(db);
            let write = VolumeWrite::down_half(sample.clone(), 42).unwrap();
            assert_eq!(write.before(), &sample);
            assert_eq!(write.target_db(), db - 0.5);
            assert_eq!(write.deadline, 42);
        }
        for db in [
            None,
            Some(-80.0),
            Some(-45.25),
            Some(0.0),
            Some(1.0),
            Some(f64::NAN),
        ] {
            assert!(VolumeWrite::down_half(Zone { db, ..zone.clone() }, 42).is_none());
        }
        for sample in [
            Zone {
                power: Power::Standby,
                ..zone.clone()
            },
            Zone {
                input: String::new(),
                ..zone.clone()
            },
            Zone {
                muted: None,
                ..zone.clone()
            },
            Zone {
                muted: Some(true),
                ..zone
            },
        ] {
            assert!(VolumeWrite::down_half(sample, 42).is_none());
        }
    }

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
