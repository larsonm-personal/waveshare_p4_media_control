//! A connection and its device state have a single task owner. Reconnection
//! is explicit, never an implicit retry of an action.
#![warn(clippy::undocumented_unsafe_blocks)]
mod value;
use core::mem;
use media_transport::now;
use zeroize::{Zeroize, Zeroizing};
pub mod android;
pub mod cast;
pub mod heos;
#[cfg(not(target_os = "espidf"))]
mod offline;
#[cfg(target_os = "espidf")]
mod sdk;
#[cfg(all(test, not(target_os = "espidf")))]
mod tests;
pub mod webos;
#[cfg(not(target_os = "espidf"))]
use offline as platform;
#[cfg(target_os = "espidf")]
use sdk as platform;

#[derive(Clone, Default)]
pub struct Peer {
    pub host: String,
    pub fingerprint: String,
    pub enroll: bool,
}
impl Peer {
    pub fn enrolling(host: &str) -> Self {
        Self {
            host: host.into(),
            enroll: true,
            ..Default::default()
        }
    }
    pub fn pinned(host: &str, pin: &str) -> Self {
        Self {
            host: host.into(),
            fingerprint: pin.into(),
            enroll: false,
        }
    }
}

#[derive(Clone, Default)]
pub struct Identity {
    pub certificate: String,
    pub key: zeroize::Zeroizing<String>,
}

/// NUL-terminated PEM allocations retained for the lifetime of an IDF
/// server or client. Reject embedded terminators before crossing the ABI.
pub struct Pem {
    pub certificate: Vec<u8>,
    pub key: zeroize::Zeroizing<Vec<u8>>,
}

impl Identity {
    pub fn pem(&self) -> Option<Pem> {
        fn terminated(value: &str) -> Option<Vec<u8>> {
            if value.is_empty() || value.as_bytes().contains(&0) {
                return None;
            }
            let mut bytes = Vec::with_capacity(value.len() + 1);
            bytes.extend_from_slice(value.as_bytes());
            bytes.push(0);
            Some(bytes)
        }
        Some(Pem {
            certificate: terminated(&self.certificate)?,
            key: zeroize::Zeroizing::new(terminated(&self.key)?),
        })
    }

    pub fn generate(name: &str, rsa: bool) -> Option<Self> {
        platform::generate(name, rsa)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Unavailable,
    Refused,
    Submitted,
    Uncertain,
    Unchanged,
    Confirmed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Closed,
    Invalid,
    Timeout,
    Cancelled,
    Rejected,
    Unavailable,
}
type Result<T> = core::result::Result<T, Fault>;

#[derive(Default)]
struct Stream {
    channel: platform::Socket,
    pending: Vec<u8>,
}
impl Stream {
    fn open(&mut self, peer: &mut Peer, port: u16, identity: Option<&Identity>) -> Result<()> {
        self.close();
        self.channel.connect(peer, port, None, identity)
    }
    fn close(&mut self) {
        self.channel.close();
        self.pending.clear();
    }
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let mut remaining = bytes;
        while !remaining.is_empty() {
            match self.channel.write(remaining) {
                Ok(n) if n > 0 && n <= remaining.len() => remaining = &remaining[n..],
                _ => {
                    self.close();
                    return Err(Fault::Closed);
                }
            }
        }
        Ok(())
    }
    fn packet(&mut self, prefix: player_wire::Prefix, wait_ms: u32) -> Result<Option<Vec<u8>>> {
        let until = now() + u64::from(wait_ms);
        loop {
            if let Some(range) =
                player_wire::frame(&self.pending, prefix).map_err(|_| Fault::Invalid)?
            {
                let ready = self.pending[range.clone()].to_vec();
                self.pending.drain(..range.end);
                return Ok(Some(ready));
            }
            let timeout = until.saturating_sub(now()) as u32;
            let mut chunk = [0; 1024];
            let n = self.channel.read(&mut chunk, timeout, 2000)?;
            if n == 0 || (wait_ms != 0 && now() > until) {
                self.pending.extend_from_slice(&chunk[..n]);
                return Ok(None);
            }
            self.pending.extend_from_slice(&chunk[..n]);
        }
    }
}

enum Frame {
    Idle,
    Pong(u32),
    Chunk { n: usize, size: usize, fin: bool },
}

/// Only a reply on this socket counts. A probe, an empty read and
/// activity on the TV's other channel cannot renew the deadline.
#[derive(Default)]
struct Heartbeat {
    serial: u32,
    pong: Option<u32>,
    until: u64,
    next: u64,
}
impl Heartbeat {
    fn begin(&mut self, at: u64) {
        self.pong = None;
        self.until = at + 15_000;
        self.next = at;
    }
    fn received(&mut self, at: u64) {
        self.until = at + 15_000;
    }
    fn probe(&mut self, at: u64) -> u32 {
        self.next = at + 5_000;
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }
    fn reply(&mut self, at: u64, serial: u32) {
        if at < self.until && serial == self.serial {
            self.received(at);
            self.pong = Some(serial);
        }
    }
}

#[derive(Default)]
struct WebSocket {
    health: Heartbeat,
    channel: platform::Socket,
    // Some(empty) is meaningful for an empty, non-final first frame.
    fragment: Option<Vec<u8>>,
    remaining: usize,
}

impl WebSocket {
    fn close(&mut self) {
        self.channel.close();
        self.fragment.zeroize();
        self.remaining = 0;
    }
    fn connected(&self) -> bool {
        self.channel.connected()
    }
    fn open(&mut self, peer: &mut Peer, path: &str) -> Result<()> {
        self.close();
        self.channel.connect(peer, 3001, Some(path), None)?;
        self.health.begin(now());
        Ok(())
    }
    fn send(&mut self, data: Vec<u8>) -> Result<()> {
        // The ESP-IDF WebSocket masks this buffer in place.
        let mut frame = Zeroizing::new(data);
        self.channel.frame(false, &mut frame)
    }
    fn ping(&mut self) -> Result<()> {
        let mut challenge = self.health.probe(now()).to_be_bytes();
        self.channel.frame(true, &mut challenge)
    }
    fn active(&self, at: u64) -> bool {
        self.connected() && at < self.health.until
    }
    fn maintain(&mut self, at: u64) -> Result<()> {
        if !self.active(at) {
            return Err(Fault::Timeout);
        }
        if at >= self.health.next {
            self.ping()?;
        }
        Ok(())
    }
    fn receive(&mut self, wait_ms: u32) -> Result<Option<Vec<u8>>> {
        const MAX: usize = 256 * 1024;
        let mut chunk = [0; 1024];
        let (n, size, fin) = match self.channel.receive(&mut chunk, wait_ms)? {
            Frame::Idle => return Ok(None),
            Frame::Pong(serial) => {
                // A peer can answer pings in the middle of a fragmented
                // message. That must not keep an unfinished report alive.
                if self.fragment.is_none() {
                    self.health.reply(now(), serial);
                }
                return Ok(None);
            }
            Frame::Chunk { n, size, fin } => (n, size, fin),
        };
        if self.remaining == 0 {
            self.remaining = size;
        }
        let fragment = self.fragment.get_or_insert_default();
        if n > self.remaining || self.remaining > MAX - fragment.len() {
            self.close();
            return Err(Fault::Invalid);
        }
        fragment.extend_from_slice(&chunk[..n]);
        self.remaining -= n;
        if self.remaining == 0 && fin {
            return Ok(self.fragment.take());
        }
        Ok(None)
    }
}
