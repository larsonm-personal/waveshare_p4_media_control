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

#[derive(Default)]
struct WebSocket {
    channel: platform::Socket,
    fragment: Vec<u8>,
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
        self.channel.connect(peer, 3001, Some(path), None)
    }
    fn send(&mut self, data: Vec<u8>) -> Result<()> {
        // The ESP-IDF WebSocket masks this buffer in place.
        let mut frame = Zeroizing::new(data);
        self.channel.frame(false, &mut frame)
    }
    fn ping(&mut self) -> Result<()> {
        self.channel.frame(true, &mut [])
    }
    fn receive(&mut self, wait_ms: u32) -> Result<Option<Vec<u8>>> {
        const MAX: usize = 256 * 1024;
        let mut chunk = [0; 1024];
        let Some((n, size, fin)) = self.channel.receive(&mut chunk, wait_ms)? else {
            return Ok(None);
        };
        if self.remaining == 0 {
            self.remaining = size;
        }
        if n > self.remaining || self.remaining > MAX - self.fragment.len() {
            self.close();
            return Err(Fault::Invalid);
        }
        self.fragment.extend_from_slice(&chunk[..n]);
        self.remaining -= n;
        Ok((self.remaining == 0 && fin).then(|| mem::take(&mut self.fragment)))
    }
}
