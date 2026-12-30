use super::*;
use crate::value::Document;
use player_wire::{
    Prefix::Network32,
    cast::{self, Action, Envelope, PLATFORM, Request},
};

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
    fn status(&mut self, media: bool, result: &mut Json) -> Result<()> {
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
                    if let Some(on) = r.active {
                        result.set("active_input", on);
                    }
                    if let Some(off) = r.standby {
                        result.set("hdmi_standby", off);
                    }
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
                    if let Some(p) = cast::playback(status()?) {
                        let mut view = obj! {"state"=>p.state};
                        if let Some(v) = p.position {
                            view.set("position_ms", v);
                        }
                        if let Some(v) = p.duration {
                            view.set("duration_ms", v);
                        }
                        if p.live {
                            view.set("stream_type", "LIVE");
                        }
                        if !p.codecs.is_empty() {
                            view.set("codecs", p.codecs);
                        }
                        result.set("playback", view);
                    }
                    return Ok(());
                }
            }
        }
        Err(Fault::Timeout)
    }
    fn attempt(&mut self) -> Result<Json> {
        if !self.channel.channel.connected() {
            self.channel.open(&mut self.peer, 8009, None)?;
            Self::send(&mut self.channel, PLATFORM, Request::Connect)?;
        }
        let mut value = obj! {"playback"=>Json::Null};
        self.status(false, &mut value)?;
        if !self.application.is_empty() {
            self.status(true, &mut value)?;
        }
        Ok(value)
    }
    pub fn read(&mut self) -> Option<Json> {
        let result = self.attempt().ok();
        if result.is_none() {
            self.channel.close();
            self.application.clear();
        }
        result
    }
}
