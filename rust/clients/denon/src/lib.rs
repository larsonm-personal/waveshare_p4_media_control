//! Blocking receiver client for the device worker and desktop probes.
//! Commands have a separate dispatch path and are never retried.
#![forbid(unsafe_code)]
mod command;
mod xml;
pub use avr_control::{Command, Compression, DynamicVolume, Input, MenuKey, Power, SoundMode};
use media_transport::{
    http::{self, Client, Request, Server},
    now,
};
pub mod reply;
#[cfg(any(test, feature = "fixtures"))]
pub mod sample;
#[cfg(test)]
mod tests;
use reply::*;

pub const MAX_REPLY: usize = 256 * 1024;
pub const MENU_PORT: u16 = 11080;

pub use avr_control::owned::{
    InputInfo, Reading, SendResult, Signal, VolumeReply, VolumeWrite, Zone,
};

/// Blocking receiver client. Keep it on one worker and clear any stale
/// display when a read fails. Commands use a separate dispatch path.
pub struct Receiver {
    client: Client,
    host: String,
    port: u16,
    expected: String,
    verified: Option<u64>,
}
impl Receiver {
    /// Use an approved endpoint and an exact, nonempty model name.
    /// Identical models cannot be distinguished by this check alone.
    pub fn new(host: &str, model: &str, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            expected: model.into(),
            client: Client::new(Server::new(host, port, false)),
            verified: None,
        }
    }
    pub fn reset(&mut self) {
        self.client.reset();
    }
    /// A model check is reusable only while this transport still owns the
    /// checked connection. A new socket cannot inherit its diagnostics.
    pub fn session(&self) -> Option<u64> {
        self.verified
            .filter(|&id| self.client.connection() == Some(id))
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
    /// Compare only explicitly selected receivers in a read-only bench trial.
    /// Always use a fresh connection and check the model in this response.
    pub fn sample_interface(host: &str, model: &str, port: u16) -> Option<InterfaceSample> {
        let mut receiver = Self::new(host, model, port);
        interface(&receiver.identify()?)
    }
    fn identify(&mut self) -> Option<Vec<u8>> {
        if self.expected.is_empty() {
            return None;
        }
        let device = self.query(IDENTITY)?;
        if model(&device).as_ref() != Some(&self.expected) {
            self.reset();
            return None;
        }
        self.verified = self.client.connection();
        Some(device)
    }
    /// A receiver may close even the identity response. Allow exactly
    /// one follow-up on the same endpoint, then check again next time.
    fn verify(&mut self) -> Option<()> {
        if self.session().is_none() {
            self.identify()?;
        }
        Some(())
    }
    pub fn inputs(&mut self, menu_port: u16) -> Option<Vec<InputInfo>> {
        // This occasional user request always reads Deviceinfo. Start it on
        // a fresh connection because the receiver may have closed the idle
        // polling socket while the user was setting up other equipment.
        self.reset();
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
    /// Perform at most one guarded change, then read the current zone.
    /// A skipped request deliberately yields no readback. The caller
    /// decides deadlines and whether further polls are appropriate.
    pub fn volume_step(
        &mut self,
        job: Option<VolumeWrite>,
        cancelled: impl Fn() -> bool,
    ) -> VolumeReply {
        let write = job.map(|step| {
            self.send_if_unchanged(
                Command::SetVolume(step.target_db()),
                step.before(),
                step.deadline,
                cancelled,
                None,
            )
        });
        let zone = if write == Some(SendResult::Skipped) {
            None
        } else {
            self.read_zone()
        };
        VolumeReply { zone, write }
    }

    /// Read power, source, volume, mute and listening mode. `None` means
    /// no usable reading, including a model mismatch or interrupted reply.
    /// Only a valid response can establish standby.
    pub fn read_zone(&mut self) -> Option<Zone> {
        let reused = self.session().is_some();
        self.verify()?;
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
        if !before.view().can_read_signal() {
            return Some(Reading {
                zone: if self.session().is_some() {
                    before.clone()
                } else {
                    self.read_zone()?
                },
                signal: None,
            });
        }
        self.verify()?;
        let verified = self.session();
        let signal = self.query(DIAGNOSTICS).as_deref().and_then(signal);
        let zone = self.read_zone()?;
        // A broken persistent session must not join an old codec to a
        // new zone. A close-only receiver verifies each operation anew.
        let signal = signal.filter(|_| self.session() == verified && before.same_source(&zone));
        Some(Reading { zone, signal })
    }
    pub fn read(&mut self) -> Option<Reading> {
        let zone = self.read_zone()?;
        if zone.view().can_read_signal() {
            self.details(&zone)
        } else {
            // This zone is already fresh, including on a close-only server.
            Some(Reading { zone, signal: None })
        }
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
        if matches!(sent, Ok(r) if r.status == 200) {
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
        if source.is_some_and(|z| !self.read_zone().is_some_and(|v| v.same_source(z)))
            || self.verify().is_none()
        {
            return SendResult::Skipped;
        }
        self.dispatch(path, on_sent)
    }
    /// Times are measured in milliseconds from `media_transport::now`.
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
        if !current.view().allows_write(expected.view(), command) {
            return Skipped;
        }
        if command.needs_signal() {
            let Some(live) = self.details(&current) else {
                return Skipped;
            };
            if !expected.same_control_state(&live.zone)
                || !live
                    .view()
                    .allows_audio_write(signal.map(Signal::view), command)
            {
                return Skipped;
            }
        }
        if now() >= deadline || cancelled() || self.verify().is_none() {
            return Skipped;
        }
        // The identity read can itself take the rest of the original budget.
        if now() >= deadline || cancelled() {
            return Skipped;
        }
        if self.session().is_some() {
            // IDF still has the checked socket. The next request uses
            // it directly, without waiting on a new TCP handshake.
            self.dispatch(path, || {})
        } else {
            // A close-only receiver or an opaque connection pool needs
            // a last veto after connecting, before sending even the URL.
            self.reset();
            command::send(&self.host, self.port, path, deadline, cancelled)
        }
    }
}
