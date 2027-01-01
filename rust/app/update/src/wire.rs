//! espp.ota transport framing. A single request may span many USB
//! packets. Never accept a second request before the first reply.
mod bulk;
use super::{Result, Review, Source, Target, Writer};
pub use bulk::{Bulk, receive_upload};
const MAX: usize = 4096;
const FRAME: usize = MAX + 15;
const REJECT: &str = "USB frame rejected";

/// Only the framing layer knows the module and command numbers. Data and
/// review payloads borrow the receive buffer until the next USB transfer.
#[derive(Debug, Eq, PartialEq)]
pub enum Packet<'a> {
    Begin(u32),
    Data(&'a [u8]),
    Finish,
    Cancel,
    Progress(u32),
    Failure(&'a [u8]),
    Review(&'a [u8]),
}

impl Packet<'_> {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::Begin(size) => frame([0x10, 0, 1], &size.to_le_bytes()),
            Self::Data(data) => frame([0x10, 0, 2], data),
            Self::Finish => frame([0x10, 0, 3], &[]),
            Self::Cancel => frame([0x10, 0, 4], &[]),
            Self::Progress(count) => frame([0x11, 0, 5], &count.to_le_bytes()),
            Self::Failure(error) => frame([0x11, 0, 6], error),
            Self::Review(body) => frame([0x11, 1, 1], body),
        }
    }
}

fn frame(header: [u8; 3], data: &[u8]) -> Vec<u8> {
    assert!(data.len() <= MAX);
    let mut out = Vec::with_capacity(13 + data.len());
    out.extend_from_slice(b"TO");
    out.extend_from_slice(&header);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32fast::hash(&out).to_le_bytes());
    out
}

pub fn decode(bytes: &[u8]) -> Result<Option<Packet<'_>>> {
    if bytes.len() < 9 {
        return Ok(None);
    }
    if &bytes[..2] != b"TO" || bytes[2] & 0xfc != 0x10 {
        return Err(REJECT.into());
    }
    // Flag 1 adds a two-byte sequence field before the length.
    let first = 9 + usize::from(bytes[2] & 2);
    if bytes.len() < first {
        return Ok(None);
    }
    let n = u32::from_le_bytes(bytes[first - 4..first].try_into().unwrap()) as usize;
    if n > MAX {
        return Err(REJECT.into());
    }
    let end = first + n;
    if bytes.len() < end + 4 {
        return Ok(None);
    }
    if bytes[end..] != crc32fast::hash(&bytes[..end]).to_le_bytes() {
        return Err(REJECT.into());
    }
    let body = &bytes[first..end];
    let word = || -> Result<u32> {
        Ok(u32::from_le_bytes(
            body.try_into().map_err(|_| "Invalid size")?,
        ))
    };
    let packet = match [bytes[2] & !2, bytes[3], bytes[4]] {
        [0x10, 0, 1] => Packet::Begin(word()?),
        [0x10, 0, 2] => Packet::Data(body),
        [0x10, 0, 3] if body.is_empty() => Packet::Finish,
        [0x10, 0, 3] => return Err("Unexpected finish".into()),
        [0x10, 0, 4] => Packet::Cancel,
        [0x10, 0, _] => return Err("Unsupported USB command".into()),
        [0x11, 0, 5] => Packet::Progress(word()?),
        [0x11, 0, 6] => Packet::Failure(body),
        [0x11, 1, 1] => Packet::Review(body),
        _ => return Err(REJECT.into()),
    };
    Ok(Some(packet))
}
fn ok(received: usize) -> Vec<u8> {
    Packet::Progress(received as u32).encode()
}
fn failure(message: &str) -> Vec<u8> {
    let mut bytes = 1u32.to_le_bytes().to_vec();
    bytes.extend_from_slice(message.as_bytes());
    Packet::Failure(&bytes).encode()
}
pub fn finish_reply(installed: bool, received: usize) -> Vec<u8> {
    if installed {
        ok(received)
    } else {
        failure("Installation stopped")
    }
}
#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Receiving(usize),
    Reviewed(Box<Review>),
    Failed(String),
}

#[derive(Default)]
pub struct Upload {
    buffer: Vec<u8>,
    phase: Phase,
}
impl Upload {
    /// Return the declared total while waiting for another packet.
    pub fn pending(&self) -> Option<usize> {
        match self.phase {
            Phase::Idle => Some(0),
            Phase::Receiving(length) => Some(length),
            Phase::Reviewed(_) | Phase::Failed(_) => None,
        }
    }
    pub fn error(&self) -> Option<&str> {
        match &self.phase {
            Phase::Failed(error) => Some(error),
            _ => None,
        }
    }
    /// A completed review can be handed to the approval task exactly once.
    pub fn into_review(self) -> Result<Review> {
        match self.phase {
            Phase::Reviewed(review) => Ok(*review),
            Phase::Failed(message) => Err(message),
            _ => Err("Incomplete transfer".into()),
        }
    }

    pub fn receive(&mut self, writer: &mut Writer<impl Target>, data: &[u8]) -> Vec<u8> {
        match self.frame(writer, data) {
            Ok(reply) => reply,
            Err(e) => {
                writer.abort();
                let reply = failure(&e);
                self.phase = Phase::Failed(e);
                reply
            }
        }
    }
    fn frame(&mut self, writer: &mut Writer<impl Target>, data: &[u8]) -> Result<Vec<u8>> {
        if self.pending().is_none() {
            return Err("USB session closed".into());
        }
        if data.len() > FRAME - self.buffer.len() {
            return Err(REJECT.into());
        }
        self.buffer.extend_from_slice(data);
        let Some(packet) = decode(&self.buffer)? else {
            return Ok(Vec::new());
        };
        match packet {
            Packet::Begin(size) => {
                if !matches!(self.phase, Phase::Idle) {
                    return Err("Already receiving".into());
                }
                writer.begin(size as usize, Source::Usb)?;
                self.phase = Phase::Receiving(size as usize);
            }
            Packet::Data(body) => {
                if !matches!(self.phase, Phase::Receiving(_)) || body.is_empty() {
                    return Err("Unexpected data".into());
                }
                writer.write(body)?;
            }
            Packet::Finish => {
                if !matches!(self.phase, Phase::Receiving(_)) {
                    return Err("Unexpected finish".into());
                }
                let review = writer.complete()?;
                let reply = review.describe().to_string();
                if reply.len() > MAX {
                    return Err("Review unavailable".into());
                }
                self.phase = Phase::Reviewed(Box::new(review));
                self.buffer.clear();
                return Ok(Packet::Review(reply.as_bytes()).encode());
            }
            Packet::Cancel => return Err("Transfer cancelled".into()),
            Packet::Progress(_) | Packet::Review(_) | Packet::Failure(_) => {
                return Err(REJECT.into());
            }
        }
        self.buffer.clear();
        Ok(ok(writer.received()))
    }
}
