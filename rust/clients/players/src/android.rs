use super::*;
use player_wire::{
    Prefix::Varint,
    android::{Pair, Status},
};

#[derive(Clone, Default)]
pub struct Connection {
    pub peer: Peer,
    pub identity: Identity,
}

#[derive(Default)]
pub struct Pairing {
    channel: Stream,
    connection: Connection,
}

impl Pairing {
    fn request(&mut self, step: Pair, data: &[u8]) -> Result<()> {
        if data.len() > 65536 {
            return Err(Fault::Invalid);
        }
        let mut out = vec![0; data.len() + 48];
        let n = step.request(data, &mut out).map_err(|_| Fault::Invalid)?;
        self.channel.write(&out[..n])?;
        let reply = self.channel.packet(Varint, 5500)?.ok_or(Fault::Timeout)?;
        if step.acknowledged(&reply) != Ok(true) {
            return Err(Fault::Rejected);
        }
        Ok(())
    }
    pub fn start(&mut self, host: &str, name: &str, cancelled: impl Fn() -> bool) -> Result<()> {
        self.channel.close();
        if cancelled() {
            return Err(Fault::Cancelled);
        }
        let identity = Identity::generate(name, true).ok_or(Fault::Unavailable)?;
        if cancelled() {
            return Err(Fault::Cancelled);
        }
        self.connection = Connection {
            identity,
            peer: Peer::enrolling(host),
        };
        self.channel.open(
            &mut self.connection.peer,
            6467,
            Some(&self.connection.identity),
        )?;
        self.request(Pair::Hello, name.as_bytes())?;
        self.request(Pair::Options, &[])?;
        self.request(Pair::Configure, &[])
    }
    pub fn finish(mut self, code: &str) -> Option<Connection> {
        if !self.channel.channel.connected()
            || code.len() != 6
            || !code.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return None;
        }
        let value = u32::from_str_radix(code, 16).ok()?.to_be_bytes();
        let mut data = platform::public(self.connection.identity.certificate.as_bytes(), true)?;
        data.extend(platform::public(&self.channel.channel.peer_der, false)?);
        data.extend_from_slice(&value[2..]);
        let proof = platform::hash(&data)?;
        if proof[0] != value[1] {
            return None;
        }
        self.request(Pair::Proof, &proof).ok()?;
        self.channel.close();
        Some(self.connection)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub model: String,
    pub app: String,
    pub on: Option<bool>,
    pub revision: u32,
    pub features: u32,
}

impl Reading {
    fn status(&self) -> Status<'_> {
        Status {
            model: self.model.as_bytes(),
            app: self.app.as_bytes(),
            on: self.on,
            revision: self.revision,
            features: self.features,
        }
    }

    pub fn keys(&self) -> impl Iterator<Item = &'static str> {
        self.status().keys()
    }
}

#[derive(Default)]
pub struct Remote {
    channel: Stream,
    reading: Reading,
    last_message: u64,
}

impl Remote {
    pub fn reading(&self) -> &Reading {
        &self.reading
    }
    pub fn connected(&self) -> bool {
        self.channel.channel.connected()
    }
    pub fn close(&mut self) {
        self.channel.close();
        self.reading.on = None;
        self.reading.app.clear();
        self.reading.features = 0;
        self.reading.revision = self.reading.revision.wrapping_add(1);
    }
    pub fn open(&mut self, connection: &mut Connection) -> Result<()> {
        self.close();
        self.last_message = now();
        if connection.peer.fingerprint.is_empty() {
            return Err(Fault::Rejected);
        }
        self.channel
            .open(&mut connection.peer, 6466, Some(&connection.identity))
    }
    fn receive(&mut self, frame: &[u8]) -> Result<()> {
        let mut out = [0; 48];
        let state = self.reading.status();
        let (next, size) = state.receive(frame, &mut out).map_err(|_| Fault::Invalid)?;
        let text = |b: &[u8]| {
            core::str::from_utf8(b)
                .map(String::from)
                .map_err(|_| Fault::Invalid)
        };
        let model = (state.model != next.model)
            .then(|| text(next.model))
            .transpose()?;
        let app = (state.app != next.app)
            .then(|| text(next.app))
            .transpose()?;
        (
            self.reading.revision,
            self.reading.features,
            self.reading.on,
        ) = (next.revision, next.features, next.on);
        if let Some(value) = model {
            self.reading.model = value;
        }
        if let Some(value) = app {
            self.reading.app = value;
        }
        self.channel.write(&out[..size])
    }
    pub fn poll(&mut self) -> bool {
        if !self.connected() {
            return false;
        }
        for _ in 0..32 {
            match self.channel.packet(Varint, 0) {
                Ok(None) if now().saturating_sub(self.last_message) < 30_000 => return true,
                Ok(Some(frame)) if self.receive(&frame).is_ok() => {
                    self.last_message = now();
                }
                _ => {
                    self.close();
                    return false;
                }
            }
        }
        true
    }
    pub fn press(
        &mut self,
        action: &str,
        revision: u32,
        cancelled: impl FnOnce() -> bool,
    ) -> Delivery {
        if !self.poll() {
            return Delivery::Unavailable;
        }
        let mut out = [0; 16];
        let Ok(Some(n)) = self.reading.status().press(action, revision, &mut out) else {
            return Delivery::Unavailable;
        };
        if cancelled() {
            return Delivery::Unavailable;
        }
        if self.channel.write(&out[..n]).is_ok() {
            Delivery::Submitted
        } else {
            Delivery::Uncertain
        }
    }
}
