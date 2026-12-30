//! Blocking receiver client for the device worker and desktop probes.
//! Commands have a separate dispatch path and are never retried.
use crate::{
    http::{self, Client, Request, Server},
    lan::now,
};
pub use avr_control::{Command, Compression, DynamicVolume, Input, MenuKey, Power, SoundMode};
pub mod reply;
#[cfg(any(test, feature = "fixtures"))]
pub mod sample;
#[cfg(test)]
mod tests;
use reply::*;

pub const MAX_REPLY: usize = 256 * 1024;
pub const MENU_PORT: u16 = 11080;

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
    pub fn view(&self) -> avr_control::Zone<'_> {
        avr_control::Zone {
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
    pub fn view(&self) -> avr_control::Signal<'_> {
        avr_control::Signal {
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
    pub fn view(&self) -> avr_control::Reading<'_> {
        avr_control::Reading {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendResult {
    Skipped,
    Acknowledged,
    Uncertain,
}

pub struct Receiver {
    client: Client,
    host: String,
    expected: String,
    identified: bool,
}
impl Receiver {
    pub fn new(host: &str, model: &str, port: u16) -> Self {
        Self {
            host: host.into(),
            expected: model.into(),
            client: Client::new(Server::new(host, port, false)),
            identified: false,
        }
    }
    pub fn reset(&mut self) {
        self.identified = false;
        self.client.reset();
    }
    fn fetch(&mut self, q: Query) -> http::Result<http::Response> {
        self.client.request(
            Request {
                path: q.path,
                body: q.body.unwrap_or_default(),
                token: None,
                limit: MAX_REPLY,
            },
            || {},
        )
    }
    fn query(&mut self, q: Query) -> Option<Vec<u8>> {
        let response = self.fetch(q).ok()?;
        (response.status == 200).then_some(response.body)
    }
    pub fn probe(host: &str) -> Option<String> {
        model(&Self::new(host, "", 8080).query(IDENTITY)?)
    }
    fn identify(&mut self) -> Option<Vec<u8>> {
        self.identified = false;
        if self.expected.is_empty() {
            return None;
        }
        let device = self.query(IDENTITY)?;
        if model(&device).as_ref() != Some(&self.expected) {
            self.reset();
            return None;
        }
        self.identified = true;
        Some(device)
    }
    pub fn inputs(&mut self, menu_port: u16) -> Option<Vec<InputInfo>> {
        let device = self.identify()?;
        let Some(mut entries) = self
            .query(INPUT_SETTINGS)
            .and_then(|data| inputs(&device, &data))
        else {
            self.reset();
            return None;
        };
        let mut menu = Self::new(&self.host, &self.expected, menu_port);
        if let Some(names) = menu.query(SOURCE_NAMES)
            && let Some(assignments) = menu.query(INPUT_ASSIGN)
        {
            assign(&mut entries, &names, &assignments);
        }
        Some(entries)
    }
    pub fn read_zone(&mut self) -> Option<Zone> {
        let reused = self.identified && self.client.connected();
        if !self.identified {
            self.identify()?;
        }
        // Only a dropped idle connection warrants one fresh read. An
        // explicit HTTP error is a real unavailable sample for the recorder.
        let reply = match self.fetch(MAIN_ZONE) {
            Err(http::Error::Offline) if reused => {
                self.reset();
                self.identify()?;
                self.fetch(MAIN_ZONE)
            }
            other => other,
        };
        let reading = match reply {
            Ok(response) if response.status == 200 => zone(&response.body),
            _ => None,
        };
        if reading.is_none() {
            self.reset();
        }
        reading
    }
    pub fn details(&mut self, before: &Zone) -> Option<Reading> {
        if !self.identified {
            self.identify()?;
        }
        if !before.view().can_read_signal() {
            return Some(Reading {
                zone: before.clone(),
                signal: None,
            });
        }
        let signal = self.query(DIAGNOSTICS).as_deref().and_then(signal);
        let zone = self.read_zone()?;
        let signal = signal.filter(|_| before.same_source(&zone));
        Some(Reading { zone, signal })
    }
    pub fn read(&mut self) -> Option<Reading> {
        let z = self.read_zone()?;
        self.details(&z)
    }
    pub fn read_for(&mut self, command: Command) -> Option<Reading> {
        if command.needs_signal() {
            self.read()
        } else {
            Some(Reading {
                zone: self.read_zone()?,
                signal: None,
            })
        }
    }
    fn dispatch(&mut self, path: &str, on_sent: impl FnOnce()) -> SendResult {
        let sent = self.client.request(
            Request {
                path,
                body: "",
                token: None,
                limit: MAX_REPLY,
            },
            on_sent,
        );
        if matches!(sent,Ok(r) if r.status==200) {
            SendResult::Acknowledged
        } else {
            self.reset();
            SendResult::Uncertain
        }
    }
    pub fn send(
        &mut self,
        command: Command,
        source: Option<&Zone>,
        on_sent: impl FnOnce(),
    ) -> SendResult {
        let mut buf = [0; 192];
        let Some(path) = command.path(&mut buf) else {
            return SendResult::Skipped;
        };
        self.reset();
        if self.identify().is_none()
            || source.is_some_and(|z| !self.read_zone().is_some_and(|v| v.same_source(z)))
        {
            return SendResult::Skipped;
        }
        self.dispatch(path, on_sent)
    }
    /// Times are measured against lan::now in milliseconds.
    pub fn send_if_unchanged(
        &mut self,
        command: Command,
        expected: &Zone,
        deadline: u64,
        cancelled: impl Fn() -> bool,
        signal: Option<&Signal>,
    ) -> SendResult {
        use SendResult::Skipped;
        let mut buf = [0; 192];
        let Some(path) = command.path(&mut buf) else {
            return Skipped;
        };
        if now() >= deadline || cancelled() {
            return Skipped;
        }
        self.reset();
        let Some(current) = self.read_zone() else {
            return Skipped;
        };
        if current.power != expected.power {
            return Skipped;
        }
        if let Command::Power(goal) = command {
            if current.power == goal {
                return Skipped;
            }
        } else if !current.same_control_state(expected) {
            return Skipped;
        }
        if command.needs_signal() {
            let Some(live) = self.details(&current) else {
                return Skipped;
            };
            if !expected.same_control_state(&live.zone)
                || live.matches(command).is_none()
                || signal.is_some_and(|s| live.signal.as_ref().map(|v| &v.codec) != Some(&s.codec))
            {
                return Skipped;
            }
        }
        if now() >= deadline || cancelled() {
            return Skipped;
        }
        self.dispatch(path, || {})
    }
}
