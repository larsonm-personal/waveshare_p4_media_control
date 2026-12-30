use super::*;
use crate::value::Document;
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
    pub state: &'static str,
    pub position_ms: Option<u32>,
    pub duration_ms: Option<u32>,
    pub live: bool,
    pub codecs: String,
}

pub struct Monitor {
    channel: Stream,
    peer: Peer,
    application: String,
    request: u32,
    scratch: Document,
}

impl Monitor {
    pub fn new(host: &str) -> Self {
        Self {
            channel: Stream::default(),
            peer: Peer::enrolling(host),
            application: String::new(),
            request: 0,
            scratch: Document::default(),
        }
    }
    fn send(channel: &mut Stream, target: &[u8], kind: Request) -> Result<()> {
        let mut out = vec![0; target.len() + 160];
        let n = kind.send(target, &mut out).map_err(|_| Fault::Invalid)?;
        channel.write(&out[..n])
    }
    fn status(&mut self, media: bool, result: &mut Reading) -> Result<()> {
        self.request = self.request.wrapping_add(1);
        let id = self.request;
        let (target, kind) = if media {
            (self.application.as_bytes(), Request::Media(id))
        } else {
            (PLATFORM, Request::Receiver(id))
        };
        Self::send(&mut self.channel, target, kind)?;
        let until = now() + 2000;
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
                Action::Receiver => {
                    let r = cast::receiver(status()?);
                    result.active_input = r.active;
                    result.hdmi_standby = r.standby;
                    let transport = r.transport.unwrap_or_default();
                    if transport != self.application {
                        self.application = transport.to_owned();
                        if !transport.is_empty() {
                            Self::send(&mut self.channel, transport.as_bytes(), Request::Connect)?;
                        }
                    }
                    return Ok(());
                }
                Action::Media => {
                    result.playback = cast::playback(status()?).map(|p| Playback {
                        state: p.state,
                        position_ms: p.position,
                        duration_ms: p.duration,
                        live: p.live,
                        codecs: p.codecs.to_owned(),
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
        self.status(false, &mut value)?;
        if !self.application.is_empty() {
            self.status(true, &mut value)?;
        }
        Ok(value)
    }
    pub fn read(&mut self) -> Option<Reading> {
        let result = self.attempt().ok();
        if result.is_none() {
            self.channel.close();
            self.application.clear();
        }
        result
    }
}
