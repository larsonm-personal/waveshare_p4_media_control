//! One read-only connection, selected by address. A reconnect starts with
//! an empty frame buffer, a new player list and no previous playback state.
mod device;
use super::*;
use crate::value::Document;
pub use device::Device;
pub use player_wire::heos::Progress;
use player_wire::heos::{Change, HeosPlayer};
use std::io::{self, Read, Write};

const ANSWER: u64 = 5_000;
const QUIET: u64 = 8_000;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Gap {
    Unavailable,
    DiscoveryTimeout,
    NoMatch,
    StateTimeout,
}
pub type Report = std::result::Result<Progress, Gap>;

#[derive(PartialEq, Eq)]
enum Stage {
    Listing,
    Initial,
    Listening,
    Checking,
    Closed,
}

/// One subscription. Drop the observer after a terminal gap.
pub struct Observer<S = Device> {
    socket: S,
    player: HeosPlayer,
    pending: Vec<u8>,
    host: String,
    document: Document,
    stage: Stage,
    registered: bool,
    state: bool,
    next: u64,
    position_at: Option<u64>,
    drain_by: Option<u64>,
}

impl<S: Read + Write> Observer<S> {
    fn new(host: &str, socket: S) -> Self {
        Self {
            socket,
            player: HeosPlayer::default(),
            pending: Vec::new(),
            host: host.into(),
            document: Document::default(),
            stage: Stage::Listing,
            registered: false,
            state: false,
            next: 0,
            position_at: None,
            drain_by: None,
        }
    }

    /// Start a read-only session on a fresh connected stream. Supply the
    /// exact address advertised by the player. Discovery selects by address,
    /// never by the first player or a previously observed player ID.
    ///
    /// Keep I/O bounded. Short read timeouts and `WouldBlock` mean idle,
    /// `Ok(0)` means EOF. Writes (including flush) must complete within the
    /// caller's budget. Use a new stream and observer after any [Gap].
    pub fn connected(address: &str, socket: S, cancelled: &impl Fn() -> bool) -> Result<Self> {
        let mut client = Self::new(address, socket);
        client.send(Change::Discover, cancelled)?;
        client.next = now() + ANSWER;
        Ok(client)
    }

    fn send(&mut self, kind: Change, cancelled: &impl Fn() -> bool) -> Result<()> {
        let mut packet = [0; 192];
        let length = self
            .player
            .requests(kind, &mut packet)
            .map_err(|_| Fault::Invalid)?;
        if cancelled() {
            return Err(Fault::Cancelled);
        }
        if length == 0 {
            return Err(Fault::Invalid);
        }
        self.socket
            .write_all(&packet[..length])
            .and_then(|()| self.socket.flush())
            .map_err(|_| Fault::Closed)
    }

    fn accept(
        &mut self,
        n: usize,
        at: u64,
        cancelled: &impl Fn() -> bool,
    ) -> std::result::Result<bool, Gap> {
        let body = self
            .document
            .read(&self.pending[..n])
            .ok_or(Gap::Unavailable)?;
        let change = self
            .player
            .accept(&self.host, body)
            .map_err(|_| Gap::Unavailable)?;
        match change {
            Change::Ignore => return Ok(false),
            Change::Subscribe => {
                self.stage = Stage::Initial;
                self.send(change, cancelled).map_err(|_| Gap::Unavailable)?;
                self.next = at + ANSWER;
                return Ok(false);
            }
            Change::Registered => self.registered = true,
            Change::State => self.state = true,
            Change::Position => self.position_at = Some(at),
            Change::AwaitMedia => {
                // Repeated track changes must not postpone rediscovery.
                self.drain_by.get_or_insert(at + ANSWER);
            }
            Change::Refresh => {
                self.drain_by = None;
                self.send(change, cancelled).map_err(|_| Gap::Unavailable)?;
            }
            Change::Report if self.player.progress().is_some_and(|p| !p.matched) => {
                return Err(Gap::NoMatch);
            }
            Change::Report => {}
            Change::Status | Change::Discover => return Err(Gap::Unavailable),
        }
        if self.player.progress().is_some_and(|p| p.position.is_none()) {
            self.position_at = None;
        }
        if !self.state || !self.registered {
            return Ok(false);
        }
        // An idle check must get a matching state. Metadata from a different
        // request cannot acknowledge it or postpone the deadline.
        if self.stage != Stage::Checking || change == Change::State {
            self.stage = Stage::Listening;
            self.next = at + QUIET;
        }
        if self.player.progress().is_some_and(|p| p.state == "PLAYING")
            && let Some(stamp) = self.position_at
        {
            if at >= stamp + QUIET {
                self.player.clear_position();
                self.position_at = None;
            } else if self.stage == Stage::Listening {
                self.next = self.next.min(stamp + QUIET);
            }
        }
        Ok(true)
    }

    /// None means no report, including an empty poll or a partial packet.
    /// A terminal gap consumes this connection. The owner chooses if and
    /// when another observer can start within its recording window.
    pub fn poll(
        &mut self,
        cancelled: &impl Fn() -> bool,
    ) -> std::result::Result<Option<Progress>, Gap> {
        let result = if self.stage == Stage::Closed || cancelled() {
            Err(Gap::Unavailable)
        } else {
            self.poll_at(now(), cancelled)
        };
        if result.is_err() {
            self.stage = Stage::Closed;
        }
        result
    }

    fn poll_at(
        &mut self,
        at: u64,
        cancelled: &impl Fn() -> bool,
    ) -> std::result::Result<Option<Progress>, Gap> {
        if self.drain_by.is_some_and(|limit| at >= limit) {
            return Err(Gap::Unavailable);
        }
        if at >= self.next {
            match self.stage {
                Stage::Listing => return Err(Gap::DiscoveryTimeout),
                Stage::Initial => return Err(Gap::StateTimeout),
                Stage::Closed | Stage::Checking => return Err(Gap::Unavailable),
                Stage::Listening => {
                    self.send(Change::Status, cancelled)
                        .map_err(|_| Gap::Unavailable)?;
                    self.stage = Stage::Checking;
                    self.next = at + ANSWER;
                }
            }
        }
        let mut block = [0; 1024];
        let mut search = self.pending.len().saturating_sub(1);
        let n = match self.socket.read(&mut block) {
            Ok(0) => return Err(Gap::Unavailable),
            Ok(n) if n <= block.len() => n,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                return Ok(None);
            }
            _ => return Err(Gap::Unavailable),
        };
        let mut received = false;
        self.pending.extend_from_slice(&block[..n]);
        while let Some(pos) = self.pending[search..].windows(2).position(|v| v == b"\r\n") {
            let end = search + pos;
            if end > 32768 {
                return Err(Gap::Unavailable);
            }
            if end > 0 {
                received |= self.accept(end, at, cancelled)?;
            }
            self.pending.drain(..end + 2);
            search = 0;
        }
        if self.pending.len() > 32768
            && !(self.pending.len() == 32769 && self.pending.last() == Some(&b'\r'))
        {
            return Err(Gap::Unavailable);
        }
        Ok(if received {
            self.player.progress()
        } else {
            None
        })
    }
}

#[cfg(all(test, not(target_os = "espidf")))]
mod tests;
