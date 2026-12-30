//! One read-only connection, selected by address. A reconnect starts with
//! an empty frame buffer, a new player list and no previous playback state.
use super::*;
use crate::value::Document;
pub use player_wire::heos::Progress;
use player_wire::heos::{Change, HeosPlayer};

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

#[derive(Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Listing,
    Initial,
    Listening,
    Checking,
}

#[derive(Default)]
pub struct Observer {
    socket: platform::Socket,
    player: HeosPlayer,
    pending: Vec<u8>,
    host: String,
    document: Document,
    stage: Stage,
    registered: bool,
    state: bool,
    next: u64,
    position_at: Option<u64>,
}

impl Observer {
    pub fn open(address: &str, cancelled: &impl Fn() -> bool) -> Result<Self> {
        let mut client = Self {
            host: address.into(),
            ..Self::default()
        };
        client.socket.tcp(address, 1255)?;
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
        if length == 0 || self.socket.write(&packet[..length])? != length {
            return Err(Fault::Closed);
        }
        Ok(())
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
            Change::Refresh => {
                self.position_at = None;
                self.send(change, cancelled).map_err(|_| Gap::Unavailable)?;
            }
            Change::Report if self.player.progress().is_some_and(|p| !p.matched) => {
                return Err(Gap::NoMatch);
            }
            Change::Report => {}
            Change::Status | Change::Discover => return Err(Gap::Unavailable),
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
        self.poll_at(now(), cancelled)
    }

    fn poll_at(
        &mut self,
        at: u64,
        cancelled: &impl Fn() -> bool,
    ) -> std::result::Result<Option<Progress>, Gap> {
        if at >= self.next {
            match self.stage {
                Stage::Listing => return Err(Gap::DiscoveryTimeout),
                Stage::Initial => return Err(Gap::StateTimeout),
                Stage::Checking => return Err(Gap::Unavailable),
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
        let n = self
            .socket
            .read(&mut block, 0, 1000)
            .map_err(|_| Gap::Unavailable)?;
        if n == 0 {
            return Ok(None);
        }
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
