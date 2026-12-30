use super::*;
use crate::value::Document;
pub use player_wire::heos::Progress;
use player_wire::heos::{Change, HeosPlayer};

#[derive(Default)]
pub struct Observer {
    socket: platform::Socket,
    player: HeosPlayer,
    pending: Vec<u8>,
    host: String,
    document: Document,
}

impl Observer {
    pub fn reading(&self) -> Option<Progress> {
        self.player.progress()
    }
    pub fn open(&mut self, address: &str) -> Result<()> {
        self.socket.close();
        self.pending.clear();
        self.player = HeosPlayer::default();
        self.host = address.into();
        self.socket.tcp(address, 1255)?;
        self.send(Change::Discover)
    }
    fn send(&mut self, kind: Change) -> Result<()> {
        let mut packet = [0; 192];
        let length = self
            .player
            .requests(kind, &mut packet)
            .map_err(|_| Fault::Invalid)?;
        if length > 0 && self.socket.write(&packet[..length])? != length {
            return Err(Fault::Closed);
        }
        Ok(())
    }
    fn accept(&mut self, n: usize) -> Result<()> {
        let body = self
            .document
            .read(&self.pending[..n])
            .ok_or(Fault::Invalid)?;
        let change = self
            .player
            .accept(&self.host, body)
            .map_err(|_| Fault::Invalid)?;
        if change == Change::Ignore {
            return Ok(());
        }
        self.send(change)
    }
    pub fn poll(&mut self) -> Result<()> {
        let mut block = [0; 1024];
        let mut search = self.pending.len().saturating_sub(1);
        let n = self.socket.read(&mut block, 0, 1000)?;
        if n == 0 {
            return Ok(());
        }
        self.pending.extend_from_slice(&block[..n]);
        while let Some(pos) = self.pending[search..].windows(2).position(|v| v == b"\r\n") {
            let end = search + pos;
            if end > 32768 {
                return Err(Fault::Invalid);
            }
            if end > 0 {
                self.accept(end)?;
            }
            self.pending.drain(..end + 2);
            search = 0;
        }
        if self.pending.len() <= 32768
            || (self.pending.len() == 32769 && self.pending.last() == Some(&b'\r'))
        {
            Ok(())
        } else {
            Err(Fault::Invalid)
        }
    }
}
