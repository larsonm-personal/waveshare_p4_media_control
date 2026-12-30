//! No default host equipment backend. Tests feed recorded bytes explicitly.
use super::*;

use std::collections::VecDeque;

pub fn generate(_: &str, _: bool) -> Option<Identity> {
    None
}
pub fn public(_: &[u8], _: bool) -> Option<Vec<u8>> {
    None
}
pub fn hash(_: &[u8]) -> Option<[u8; 32]> {
    None
}

#[derive(Default)]
pub(super) struct Socket {
    pub peer_der: Vec<u8>,
    pub replies: VecDeque<Vec<u8>>,
    pub writes: Vec<Vec<u8>>,
    pub active: bool,
    pub echo: bool,
    pong: Option<u32>,
}
impl Socket {
    pub fn connect(
        &mut self,
        _: &mut Peer,
        _: u16,
        _: Option<&str>,
        _: Option<&Identity>,
    ) -> Result<()> {
        self.active = !self.replies.is_empty();
        self.active.then_some(()).ok_or(Fault::Unavailable)
    }
    pub fn tcp(&mut self, _: &str, _: u16) -> Result<()> {
        self.active = !self.replies.is_empty();
        self.active.then_some(()).ok_or(Fault::Unavailable)
    }
    pub fn close(&mut self) {
        self.active = false;
        self.pong = None;
    }
    pub fn connected(&self) -> bool {
        self.active
    }
    pub fn write(&mut self, b: &[u8]) -> Result<usize> {
        if !self.active {
            return Err(Fault::Closed);
        }
        self.writes.push(b.to_vec());
        Ok(b.len())
    }
    pub fn read(&mut self, b: &mut [u8], _: u32, _: u32) -> Result<usize> {
        if !self.active {
            return Err(Fault::Closed);
        }
        let Some(next) = self.replies.front_mut() else {
            return Ok(0);
        };
        let n = next.len().min(b.len());
        b[..n].copy_from_slice(&next[..n]);
        next.drain(..n);
        if next.is_empty() {
            self.replies.pop_front();
        }
        Ok(n)
    }
    pub fn frame(&mut self, ping: bool, b: &mut [u8]) -> Result<()> {
        if !ping {
            self.write(b)?;
        } else if self.echo {
            self.pong = b.try_into().ok().map(u32::from_be_bytes);
        }
        Ok(())
    }
    pub fn receive(&mut self, b: &mut [u8], wait: u32) -> Result<Frame> {
        if let Some(serial) = self.pong.take() {
            return Ok(Frame::Pong(serial));
        }
        let size = self.replies.front().map_or(0, Vec::len);
        let n = self.read(b, wait, 0)?;
        Ok(if size == 0 {
            Frame::Idle
        } else {
            Frame::Chunk {
                n,
                size,
                fin: n == size,
            }
        })
    }
}
