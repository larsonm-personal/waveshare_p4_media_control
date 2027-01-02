//! Convert reports from the selected, bonded input to one-shot dial actions
//! or player edges. Only the room knows the current bindings and destination.
#[cfg(any(test, feature = "board-ble"))]
pub(crate) mod callbacks;
pub mod keys;
pub mod pairing;
pub mod player;
pub mod recovery;

use hid_input::{
    host::{Event, Peer},
    media_keys::LinkId,
};
use puck_policy::{
    dial::browser::Action,
    shortcuts::{Modifiers, Trigger},
};
use puck_profiles::{
    Store,
    devices::{Devices, input::Input},
};

#[derive(Debug, PartialEq)]
pub enum Edge {
    Dial(Action),
    Media(u16),
    Release,
}

/// The owner feeds fresh stack facts on each report. A raw SDK connection
/// handle can be recycled. The adapter assigns strictly increasing nonzero
/// tokens per role, without wrapping, for the lifetime of the room.
#[derive(Default)]
pub struct InputLink {
    input: Input,
    peer: Option<Peer>,
    last_token: u16,
    held: bool,
    revoked: bool,
}

impl InputLink {
    pub fn attach(
        &mut self,
        devices: &Devices,
        store: &impl Store,
        peer: Peer,
        map: u8,
        descriptor: &[u8],
    ) -> Result<bool, String> {
        if self.revoked || peer.token.get() <= self.last_token {
            return Ok(false);
        }
        let accepted = self.input.attach(devices, store, peer, map, descriptor)?;
        if accepted {
            self.peer = Some(peer);
            self.last_token = peer.token.get();
        }
        Ok(accepted)
    }

    pub fn connected(&self) -> bool {
        self.peer.is_some()
    }

    /// Consume immediately on the room task. Never queue a resolved action
    /// for a later screen. Blocked presses still advance the HID decoder.
    pub fn report(
        &mut self,
        peer: Peer,
        map: u8,
        reference: u16,
        bytes: &[u8],
        now: u64,
        enabled: bool,
    ) -> Option<Edge> {
        let current = self.peer?;
        if current.token != peer.token {
            return None;
        }
        if !peer.trusted(current.identity) {
            return self.stop();
        }
        match self.input.report(peer, map, reference, bytes, now)? {
            Event::Release => self.release(),
            _ if !enabled => None,
            Event::Plain(usage) => {
                self.held = true;
                Some(Edge::Dial(Action::Usage(usage)))
            }
            Event::Shortcut(key) => {
                let modifiers = Modifiers::from_keys(key.ctrl, key.shift);
                let trigger = Trigger::new(key.usage, modifiers)?;
                Some(Edge::Dial(Action::Shortcut(trigger)))
            }
            Event::Media(action) => {
                self.held = true;
                Some(Edge::Media(action))
            }
            Event::Learned(_) => None,
        }
    }

    /// Plain keys can start repeating navigation. Always forward the end
    /// of the press, even after the screen stops accepting new input.
    fn release(&mut self) -> Option<Edge> {
        std::mem::take(&mut self.held).then_some(Edge::Release)
    }

    pub fn disconnect(&mut self, token: LinkId) -> Option<Edge> {
        if self.peer?.token != token {
            return None;
        }
        self.stop()
    }

    pub fn revoked(&self) -> bool {
        self.revoked
    }

    /// A failed local erase still blocks reconnects in this session.
    pub fn forget(
        &mut self,
        devices: &mut Devices,
        store: &impl Store,
        release: impl FnOnce(),
    ) -> Result<(), String> {
        self.revoked = true;
        if self.stop() == Some(Edge::Release) {
            release();
        }
        self.input.forget(devices, store, || {})?;
        self.revoked = false;
        Ok(())
    }

    pub fn stop(&mut self) -> Option<Edge> {
        self.peer = None;
        self.input.stop();
        self.release()
    }
}

#[cfg(all(test, feature = "hid-trial"))]
pub(crate) mod tests;
