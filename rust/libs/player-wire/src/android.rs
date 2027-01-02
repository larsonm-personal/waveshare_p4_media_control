//! Android TV Remote v2 control and pairing messages. All output includes
//! the length prefix. Keep the SDK identity and proof with the TLS client.
use super::{Error, Message, Prefix::Varint, Result, packet};

mod keyboard;
pub use keyboard::{Focus, valid_text};

const KEYS: u32 = 2;
const IME: u32 = 4;
const REQUESTED: u32 = 1 | KEYS | IME | 32; // ping, keys, foreground app, power
const SYSTEM: &[(&str, u8)] = &[
    ("up", 19),
    ("down", 20),
    ("left", 21),
    ("right", 22),
    ("select", 23),
    ("back", 4),
    ("home", 3),
    ("settings", 176),
];
const APP: &[(&str, u8)] = &[
    ("app_menu", 82),
    ("captions_toggle", 175),
    ("toggle", 85),
    ("forward", 90),
    ("rewind", 89),
    ("play", 126),
    ("pause", 127),
    ("previous", 88),
    ("next", 87),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status<'a> {
    pub model: &'a [u8],
    pub app: &'a [u8],
    pub on: Option<bool>,
    pub revision: u32,
    /// Input focus is narrower than the playback route. An edit
    /// must not end observation of the same Cast session.
    pub text_revision: u32,
    pub features: u32,
    pub focus: Focus,
}

impl Status<'_> {
    fn available(&self) -> impl Iterator<Item = &'static (&'static str, u8)> + use<> {
        let enabled = self.on == Some(true) && self.features & KEYS != 0;
        let app = enabled && !self.app.is_empty();
        SYSTEM
            .iter()
            .filter(move |_| enabled)
            .chain(APP.iter().filter(move |_| app))
    }
    pub fn keys(&self) -> impl Iterator<Item = &'static str> + use<> {
        self.available().map(|&(name, _)| name)
    }
    /// No output for an obsolete revision, unavailable key or missing app.
    /// The caller still checks the connection and cancellation before writing.
    pub fn press(&self, action: &str, revision: u32, out: &mut [u8]) -> Result<Option<usize>> {
        if revision != self.revision {
            return Ok(None);
        }
        let Some(&(_, code)) = self.available().find(|k| k.0 == action) else {
            return Ok(None);
        };
        packet(out, Varint, |w| {
            w.group(10, |w| {
                w.number(1, u64::from(code))?;
                w.number(2, 3)
            })
        })
        .map(Some)
    }

    /// Apply one complete payload. Unchanged text still borrows the old
    /// status. Changed fields borrow the packet, so copy before consuming it.
    pub fn receive<'a>(&'a self, input: &'a [u8], out: &mut [u8]) -> Result<(Status<'a>, usize)> {
        let mut next = *self;
        let msg = Message(input);
        let size = if let Some(f) = msg.find(1)? {
            let config = Message(f.data);
            let model = config.nested(2)?.bytes(1)?;
            let bits = (config.number(1)? as u32) & REQUESTED;
            if self.model != model || self.features != bits {
                next.revision = next.revision.wrapping_add(1);
            }
            next.focus = Focus::default();
            next.model = model;
            next.features = bits;
            packet(out, Varint, |w| {
                w.group(1, |w| {
                    w.number(1, u64::from(bits))?;
                    w.group(2, |w| {
                        w.number(3, 1)?;
                        w.bytes(4, b"1")?;
                        w.bytes(5, b"atvremote")?;
                        w.bytes(6, b"1.0")
                    })
                })
            })?
        } else if msg.find(2)?.is_some() {
            packet(out, Varint, |w| {
                w.group(2, |w| w.number(1, u64::from(self.features)))
            })?
        } else if msg.find(3)?.is_some() {
            return Err(Error::Invalid);
        } else if let Some(f) = msg.find(8)? {
            let id = Message(f.data).number(1)?;
            packet(out, Varint, |w| w.group(9, |w| w.number(1, id)))?
        } else {
            0
        };
        // A ping can arrive in the same message as a change of focus.
        if let Some(f) = msg.find(20)? {
            let field = Message(f.data);
            next.app = field.nested(1)?.bytes(12)?;
            next.focus = Focus::from_app(field)?;
        }
        if let Some(f) = msg.find(22)? {
            next.focus.show(Message(f.data))?;
        }
        if msg.find(21)?.is_some() {
            // Another edit can change the cursor or its owner even
            // without a package change. Wait for a fresh field report.
            next.focus = Focus::default();
        }
        if let Some(f) = msg.find(40)? {
            let on = Message(f.data).number(1)? != 0;
            if self.on != Some(on) {
                next.on = Some(on);
                next.revision = next.revision.wrapping_add(1);
            }
        }
        // Discard late reports throughout sleep, but accept an app or
        // field arriving in the same message as the wake notification.
        if next.on == Some(false) {
            next.app = &[];
            next.focus = Focus::default();
        } else if next.app != self.app {
            next.revision = next.revision.wrapping_add(1);
        }
        if next.revision != self.revision || next.focus != self.focus {
            next.text_revision = self.text_revision.wrapping_add(1);
        }
        Ok((next, size))
    }
}

/// Pairing remains interactive. A caller supplies the proof only after
/// checking the user's code against the two public identities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
    Hello,
    Options,
    Configure,
    Proof,
}

impl Pair {
    pub fn request(self, data: &[u8], out: &mut [u8]) -> Result<usize> {
        packet(out, Varint, |w| {
            w.number(1, 2)?;
            w.number(2, 200)?;
            match self {
                Self::Hello => w.group(10, |w| {
                    w.bytes(1, b"atvremote")?;
                    w.bytes(2, data)
                }),
                Self::Options | Self::Configure => {
                    let options = self == Self::Options;
                    w.group(if options { 20 } else { 30 }, |w| {
                        w.group(1, |w| {
                            w.number(1, 3)?;
                            w.number(2, 6)
                        })?;
                        w.number(if options { 3 } else { 2 }, 1)
                    })
                }
                Self::Proof if data.len() == 32 => w.group(40, |w| w.bytes(1, data)),
                Self::Proof => Err(Error::Invalid),
            }
        })
    }

    pub fn acknowledged(self, payload: &[u8]) -> Result<bool> {
        let tag = match self {
            Self::Hello => 11,
            Self::Options => 20,
            Self::Configure => 31,
            Self::Proof => 41,
        };
        let msg = Message(payload);
        Ok(msg.number(2)? == 200 && msg.find(tag)?.is_some())
    }
}
