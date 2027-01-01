//! Convert reports from the selected, bonded input to one-shot dial actions
//! or player edges. Only the room knows the current bindings and destination.
pub mod pairing;
pub mod player;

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
/// handle can be recycled, so a link token must identify one attachment.
#[derive(Default)]
pub struct InputLink {
    input: Input,
    media_held: bool,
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
        if self.revoked {
            return Ok(false);
        }
        self.input.attach(devices, store, peer, map, descriptor)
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
        match self.input.report(peer, map, reference, bytes, now)? {
            Event::Release => self.release(),
            _ if !enabled => None,
            Event::Plain(usage) => Some(Edge::Dial(Action::Usage(usage))),
            Event::Shortcut(key) => {
                let modifiers = Modifiers::from_keys(key.ctrl, key.shift);
                let trigger = Trigger::new(key.usage, modifiers)?;
                Some(Edge::Dial(Action::Shortcut(trigger)))
            }
            Event::Media(action) => {
                self.media_held = true;
                Some(Edge::Media(action))
            }
            Event::Learned(_) => None,
        }
    }

    /// Keyboard input is already a single tap. Only a media press requires
    /// a release, including when the room has stopped accepting new keys.
    fn release(&mut self) -> Option<Edge> {
        std::mem::take(&mut self.media_held).then_some(Edge::Release)
    }

    pub fn disconnect(&mut self, token: LinkId) -> Option<Edge> {
        self.input.disconnect(token)?;
        self.release()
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
        self.input.stop();
        self.release()
    }
}

#[cfg(all(test, feature = "hid-trial"))]
mod tests;
