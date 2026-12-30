//! Synthetic AVR replies shared by the parser and the P4 loopback test.
use super::*;
pub const MODEL: &[u8] = include_bytes!("../../fixtures/denon/model.xml");
pub const SOURCES: &[u8] = include_bytes!("../../fixtures/denon/sources.xml");
pub const LABELS: &[u8] = include_bytes!("../../fixtures/denon/labels.xml");
pub const NAMES: &[u8] = include_bytes!("../../fixtures/denon/names.xml");
pub const ASSIGNMENTS: &[u8] = include_bytes!("../../fixtures/denon/assignments.xml");
pub const DISC: &[u8] = include_bytes!("../../fixtures/denon/disc.xml");
pub const PLAYER: &[u8] = include_bytes!("../../fixtures/denon/player.xml");
pub const INFO: &[u8] = include_bytes!("../../fixtures/denon/info.xml");
pub const STANDBY: &[u8] = include_bytes!("../../fixtures/denon/standby.xml");

pub fn correct_inputs(v: &[InputInfo]) -> bool {
    v.len() == 3
        && v[0].source == "Blu-ray"
        && v[0].label == "Player & TV"
        && v[0].visible == Some(false)
        && v[1].source == "Media Player"
        && v[1].visible == Some(true)
        && v[1].label == v[0].label
        && v[2].source == "GAME1"
        && v[2].label.is_empty()
        && v[2].visible.is_none()
}
pub fn is_disc(reading: &Reading) -> bool {
    let z = &reading.zone;
    let Some(s) = &reading.signal else {
        return false;
    };
    z.power == Power::On
        && z.input == "BD"
        && z.db == Some(-42.5)
        && z.muted == Some(false)
        && z.mode == "Stereo"
        && s.codec == "PCM"
        && s.sample_rate == "48 kHz"
        && s.channels == ["FL", "FR"]
        && s.hdr_in == "HDR10"
        && s.hdr_out.is_empty()
        && s.hdmi_in == "2160p"
        && s.hdmi_out == "1080p"
        && s.compression == Some(Compression::Medium)
        && s.loudness.is_none()
        && s.dynamic_volume == Some(DynamicVolume::Light)
        && s.dynamic_eq == Some(true)
}

pub mod http;

pub fn level(db: &str, input: &str) -> Vec<u8> {
    format!("<rx><cmd><zone1>ON</zone1></cmd><cmd><zone1><source>{input}</source></zone1></cmd><cmd><zone1><volume>{db}</volume></zone1></cmd><cmd><zone1>off</zone1></cmd><cmd><surround>Stereo</surround></cmd></rx>").into_bytes()
}
