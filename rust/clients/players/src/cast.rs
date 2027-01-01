use super::*;
use crate::value::Document;
pub use player_wire::cast::Captions;
use player_wire::{
    Prefix::Network32,
    cast::{self, Action, Envelope, PLATFORM, Request},
};

/// The protocol parser borrows text from a short-lived packet. Keep
/// only the fields exposed to the room, including optional clock values.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Reading {
    pub active_input: Option<bool>,
    pub hdmi_standby: Option<bool>,
    pub playback: Option<Playback>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playback {
    pub captions: Option<Captions>,
    pub state: &'static str,
    pub position_ms: Option<u32>,
    pub duration_ms: Option<u32>,
    pub live: bool,
    pub codecs: String,
}

pub struct Monitor {
    channel: Stream,
    peer: Peer,
    transport: String,
    session: String,
    request: u32,
    scratch: Document,
}

impl Monitor {
    pub fn new(host: &str) -> Self {
        Self {
            channel: Stream::default(),
            peer: Peer::enrolling(host),
            transport: String::new(),
            session: String::new(),
            request: 0,
            scratch: Document::default(),
        }
    }
    fn send(channel: &mut Stream, target: &[u8], kind: Request) -> Result<()> {
        let mut out = vec![0; target.len() + 160];
        let n = kind.send(target, &mut out).map_err(|_| Fault::Invalid)?;
        channel.write(&out[..n])
    }
    fn status(&mut self, media: bool, result: &mut Reading, deadline: u64) -> Result<()> {
        if now() >= deadline {
            return Err(Fault::Timeout);
        }
        // Request zero is reserved for unsolicited receiver updates.
        self.request = self.request.wrapping_add(1).max(1);
        let id = self.request;
        let (target, kind) = if media {
            (self.transport.as_bytes(), Request::Media(id))
        } else {
            (PLATFORM, Request::Receiver(id))
        };
        Self::send(&mut self.channel, target, kind)?;
        let until = (now() + 2000).min(deadline);
        while now() < until {
            let Some(bytes) = self.channel.packet(Network32, 150)? else {
                continue;
            };
            let Some(packet) = Envelope::parse(&bytes).map_err(|_| Fault::Invalid)? else {
                continue;
            };
            let Some(data) = self.scratch.read(packet.body) else {
                continue;
            };
            let name = data
                .0
                .get("type")
                .and_then(|v| v.text())
                .unwrap_or_default();
            let request = data
                .0
                .get("requestId")
                .and_then(|v| v.integer())
                .and_then(|n| n.try_into().ok());
            let status = || {
                data.0
                    .get("status")
                    .map(crate::value::Doc)
                    .ok_or(Fault::Invalid)
            };
            match packet.action(target, kind, name, request) {
                Action::Ignore => continue,
                Action::Reply => Self::send(&mut self.channel, packet.source, Request::Pong)?,
                Action::Closed => return Err(Fault::Closed),
                Action::Notice => {
                    let Some(status) = data.0.get("status") else {
                        continue;
                    };
                    if status.get("applications").is_some() {
                        let r = cast::receiver(crate::value::Doc(status));
                        if !r.application.is_some_and(|a| {
                            a.transport == self.transport && a.session == self.session
                        }) {
                            // Even a change away and back retires this media read.
                            self.session.clear();
                            result.playback = None;
                        }
                    }
                }
                Action::Receiver => {
                    let r = cast::receiver(status()?);
                    result.active_input = r.active;
                    result.hdmi_standby = r.standby;
                    let (transport, session) =
                        r.application.map_or(("", ""), |a| (a.transport, a.session));
                    if session != self.session || transport != self.transport {
                        result.playback = None;
                        session.clone_into(&mut self.session);
                        transport.clone_into(&mut self.transport);
                        if !transport.is_empty() {
                            Self::send(&mut self.channel, transport.as_bytes(), Request::Connect)?;
                        }
                    }
                    return Ok(());
                }
                Action::Media => {
                    if self.session.is_empty() {
                        return Ok(());
                    }
                    result.playback = cast::playback(status()?).map(|p| Playback {
                        state: p.state,
                        position_ms: p.position,
                        duration_ms: p.duration,
                        live: p.live,
                        codecs: p.codecs.to_owned(),
                        captions: p.captions,
                    });
                    return Ok(());
                }
            }
        }
        Err(Fault::Timeout)
    }
    fn attempt(&mut self) -> Result<Reading> {
        if !self.channel.channel.connected() {
            self.channel.open(&mut self.peer, 8009, None)?;
            Self::send(&mut self.channel, PLATFORM, Request::Connect)?;
        }
        let mut value = Reading::default();
        // Keep the original two-request budget across the closing check.
        let deadline = now() + 4000;
        self.status(false, &mut value, deadline)?;
        if !self.session.is_empty() {
            self.status(true, &mut value, deadline)?;
            if value.playback.is_some() {
                self.status(false, &mut value, deadline)?;
            }
        }
        Ok(value)
    }
    pub fn read(&mut self) -> Option<Reading> {
        let result = self.attempt().ok();
        if result.is_none() {
            self.channel.close();
            self.transport.clear();
            self.session.clear();
        }
        result
    }
}

#[cfg(all(test, not(target_os = "espidf")))]
mod tests;
