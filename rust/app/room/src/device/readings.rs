//! Borrow a coherent set of observations and current command capabilities.
//! The receiver snapshot can be retained by a pending volume operation.
use crate::TvSource;
use avr_control::owned::Reading as Receiver;
use puck_policy::bindings::{Device, catalog::Available};
use std::sync::Arc;

/// Only a port identified by the television is a physical input.
/// A foreground app with no matching port is a TV app.
#[derive(Clone, Copy, Default)]
pub struct TvReading<'a> {
    pub on: Option<bool>,
    pub input: &'a str,
    pub foreground: bool,
}

impl TvReading<'_> {
    pub fn source(self) -> TvSource {
        if self.on != Some(true) {
            return TvSource::default();
        }
        TvSource {
            app: self.input.is_empty() && self.foreground,
            input: self.input.to_owned(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct ShieldReading<'a> {
    pub on: Option<bool>,
    /// The current Android TV session offers key injection.
    pub buttons: bool,
    pub app: &'a str,
}

pub fn cast_inactive(active_input: Option<bool>, hdmi_standby: Option<bool>) -> bool {
    active_input == Some(false) || hdmi_standby == Some(true)
}

#[derive(Clone, Copy)]
pub struct CastMedia<'a> {
    pub state: &'a str,
    pub codecs: &'a str,
    pub live: bool,
    pub position: Option<u64>,
    pub duration: Option<u64>,
}

/// Borrow the exact receiver reading the user saw. The remaining fields
/// are the small part of each worker snapshot that affects the dial.
#[derive(Clone, Copy, Default)]
pub struct Readings<'a> {
    pub receiver: Option<&'a Arc<Receiver>>,
    pub receiver_stale: bool,
    pub receiver_expired: bool,
    pub inputs_expired: bool,
    pub tv: TvReading<'a>,
    pub shield: ShieldReading<'a>,
    pub cast: Option<CastMedia<'a>>,
    pub ir_ready: bool,
    pub lighting: &'a [String],
}

/// The list is known even when no API is currently reachable. No list
/// at all means the press cannot be checked and must be consumed as busy.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct DeviceKeys<'a> {
    pub receiver: Vec<&'a str>,
    pub tv: Vec<&'a str>,
    pub shield: Vec<&'a str>,
    pub disc: Vec<&'a str>,
    pub tv_inputs: Vec<String>,
}

impl DeviceKeys<'_> {
    pub fn facts(&self, device: Device, value: &str) -> Available {
        let own: &[&str] = match device {
            Device::Receiver => &self.receiver,
            Device::Tv => &self.tv,
            Device::Shield => &self.shield,
            Device::Disc => &self.disc,
        };
        Available {
            own: own.contains(&value),
            receiver: self.receiver.contains(&value),
            menu: self.receiver.contains(&"menu"),
            input: self.receiver.contains(&"input"),
            compression: self.receiver.contains(&"compression"),
            port: self.tv_inputs.iter().any(|id| id == value),
            connected: !own.is_empty(),
        }
    }
}
