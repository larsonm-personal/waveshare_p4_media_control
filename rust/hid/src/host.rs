//! One selected input on one connection. The stack owner supplies fresh
//! link facts on every callback and retires the link on disconnect, Forget,
//! entering setup or replacing the binding.
use super::{Clicker, Identity, Keyboard};
use media_keys::{KeyboardState, LinkId, Matcher, Press, UP, payload};

#[cfg(test)]
mod tests;

/// Use a fresh token for each attachment. A reused SDK handle or matching
/// display name does not identify a connection or give permission.
#[derive(Clone, Copy)]
pub struct Peer {
    pub token: LinkId,
    pub identity: Identity,
    pub central: bool,
    pub encrypted: bool,
    pub bonded: bool,
}

impl Peer {
    /// Check the current link before enrollment and again before saving.
    pub fn trusted(self, selected: Identity) -> bool {
        self.central && self.encrypted && self.bonded && self.identity == selected
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Learn,
    Clicker { button: u16, action: u16 },
    Keyboard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Learned(u16),
    Media(u16),
    Plain(u8),
    Shortcut(KeyboardState),
    Release,
}

enum Device {
    Clicker {
        decoder: Clicker,
        binding: Option<(u16, u16)>,
    },
    Keyboard {
        decoder: Keyboard,
        matcher: Matcher,
    },
}

#[derive(Clone, Copy)]
enum Held {
    Media,
    Plain(u8),
}

pub struct Host {
    selected: Identity,
    token: LinkId,
    map: u8,
    device: Option<Device>,
    held: Option<Held>,
}

impl Host {
    /// Open only after local selection and pairing. Wait for neutral
    /// before accepting input, including after a new binding or reconnect.
    pub fn open(
        selected: Identity,
        mode: Mode,
        peer: Peer,
        map: u8,
        descriptor: &[u8],
    ) -> Option<Self> {
        if !peer.trusted(selected) {
            return None;
        }
        let device = match mode {
            Mode::Keyboard => {
                let mut decoder = Keyboard::default();
                if !decoder.open(descriptor) {
                    return None;
                }
                Device::Keyboard {
                    decoder,
                    matcher: Matcher::default(),
                }
            }
            Mode::Clicker { .. } | Mode::Learn => {
                let binding = match mode {
                    Mode::Clicker { button, action } => {
                        if payload(button) == 0 || payload(action) == 0 {
                            return None;
                        }
                        Some((button, action))
                    }
                    _ => None,
                };
                let mut decoder = Clicker::default();
                if !decoder.open(descriptor) {
                    return None;
                }
                decoder.edges = media_keys::Clicker::Blocked;
                Device::Clicker { decoder, binding }
            }
        };
        Some(Self {
            selected,
            token: peer.token,
            map,
            device: Some(device),
            held: None,
        })
    }

    /// A release applies to the surviving output of the original press.
    /// Late callbacks from a previous connection cannot retire this one.
    pub fn close(&mut self, token: LinkId) -> Option<Event> {
        if token != self.token {
            return None;
        }
        self.device = None;
        self.release()
    }

    fn release(&mut self) -> Option<Event> {
        self.held.take().map(|_| Event::Release)
    }

    /// ESP-IDF supplies a 16-bit Report Reference and a separate map
    /// index. Reject out-of-range IDs instead of truncating them.
    pub fn input(&mut self, peer: Peer, map: u8, id: u16, data: &[u8]) -> Option<Event> {
        if peer.token != self.token {
            return None;
        }
        if !peer.trusted(self.selected) {
            return self.close(peer.token);
        }
        if self.map != map {
            return None;
        }
        let id = u8::try_from(id).ok()?;
        match self.device.as_mut()? {
            Device::Clicker { decoder, binding } => {
                let usage = decoder.input(id, data)?;
                if usage == UP {
                    return self.release();
                }
                let Some((button, action)) = *binding else {
                    self.device = None;
                    return Some(Event::Learned(usage));
                };
                if usage != button {
                    return None;
                }
                self.held = Some(Held::Media);
                Some(Event::Media(action))
            }
            Device::Keyboard { decoder, matcher } => {
                let keys = decoder.input(id, data)?;
                let press = matcher.classify(keys);
                if let Some(Held::Plain(held)) = self.held {
                    if keys.usage != held
                        || keys.ambiguous
                        || keys.ctrl
                        || keys.alt
                        || keys.gui
                        || keys.shift
                    {
                        return self.release();
                    }
                    return None;
                }
                match press {
                    Press::Plain => {
                        self.held = Some(Held::Plain(keys.usage));
                        Some(Event::Plain(keys.usage))
                    }
                    Press::Shortcut => Some(Event::Shortcut(keys)),
                    Press::None => None,
                }
            }
        }
    }
}
