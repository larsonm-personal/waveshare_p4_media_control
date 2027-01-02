//! One locally selected input. The Bluetooth task owns this state and
//! supplies the resolved identity and fresh security facts on each event.
//! Only a completed choice goes into the private device record.
use super::{Devices, SECRETS, Secret, Store};
use crate::prelude::*;
use hid_input::{
    Identity,
    host::{Event, Host, Mode, Peer},
    media_keys::{LinkId, payload},
};
use serde::Deserialize;
use std::sync::Arc;

/// Only the local prompt that started this test may approve its result.
/// Discard on cancellation. A new test on the same link has its own prompt.
pub struct Prompt(Arc<()>);

const ENTRY: &str = "hid_input";
const REMOVAL: &str = "hid_unbond";
const UNBOND: &str = "remove-input/v1";
const CONTEXT: &str = "selected-input/v1";

#[derive(Clone, Copy)]
pub enum Kind {
    Keyboard,
    Clicker,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    kind: u8,
    address: [u8; 6],
    map: u8,
    use_as: Binding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Binding {
    Keyboard,
    Clicker { button: u16, action: u16 },
}

enum Test {
    Testing(Box<Host>),
    Keyboard,
    Learned(u16),
}

struct Review {
    prompt: Arc<()>,
    identity: Identity,
    token: LinkId,
    map: u8,
    until: u64,
    test: Test,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Setup(Review),
    Connected(LinkId, Box<Host>),
}

const BAD: &str = "Invalid input record.";

impl Saved {
    fn identity(&self) -> Identity {
        Identity {
            kind: self.kind,
            address: self.address,
        }
    }

    fn write(&self, devices: &mut Devices, store: &impl Store, mut next: Json) -> Result<()> {
        if devices.data.get(REMOVAL).is_some() {
            return Err("Finish removing the old bond first.".into());
        }
        let value = Secret::new(serde_json::to_string(self).map_err(|_| BAD)?);
        let sealed = store.seal(SECRETS, CONTEXT, &value)?;
        next.set(ENTRY, json!(sealed));
        devices.commit(store, next)
    }
}

fn saved_input(devices: &Devices, store: &impl Store) -> Result<Option<Saved>> {
    let Some(entry) = devices.data.get(ENTRY) else {
        return Ok(None);
    };
    let clear = store.open(SECRETS, CONTEXT, entry.as_str().ok_or(BAD)?, 192)?;
    serde_json::from_str(&clear)
        .map(Some)
        .map_err(|_| BAD.into())
}

/// Revoke authority and save only the identity needed for a retry in one
/// commit. The removal record cannot be opened as a selected input.
fn retire(next: &mut Json, store: &impl Store, id: Identity) -> Result<()> {
    if next.get(REMOVAL).is_some() {
        return Err("Previous removal incomplete.".into());
    }
    let value = Secret::new(serde_json::to_string(&(id.kind, id.address)).map_err(|_| BAD)?);
    next.set(REMOVAL, json!(store.seal(SECRETS, UNBOND, &value)?));
    Ok(())
}

impl Devices {
    pub fn input_identity(&self, store: &impl Store) -> Result<Option<Identity>> {
        Ok(saved_input(self, store)?.map(|saved| saved.identity()))
    }

    pub fn input_binding(&self, store: &impl Store) -> Result<Option<Binding>> {
        Ok(saved_input(self, store)?.map(|saved| saved.use_as))
    }

    pub fn change_clicker(&mut self, store: &impl Store, action: u16) -> Result<()> {
        let mut saved = saved_input(self, store)?.ok_or(BAD)?;
        let Binding::Clicker { button, .. } = saved.use_as else {
            return Err(BAD.into());
        };
        if payload(action) == 0 {
            return Err("Unsupported button action.".into());
        }
        saved.use_as = Binding::Clicker { button, action };
        saved.write(self, store, self.data.clone())
    }

    pub fn pending_unbond(&self, store: &impl Store) -> Result<Option<Identity>> {
        let Some(entry) = self.data.get(REMOVAL) else {
            return Ok(None);
        };
        let clear = store.open(SECRETS, UNBOND, entry.as_str().ok_or(BAD)?, 64)?;
        let (kind, address) = serde_json::from_str(&clear).map_err(|_| BAD)?;
        Ok(Some(Identity { kind, address }))
    }

    pub fn confirm_unbond(&mut self, store: &impl Store, id: Identity) -> Result<()> {
        if self.pending_unbond(store)? != Some(id) {
            return Err("No matching input removal.".into());
        }
        let mut next = self.data.clone();
        next.as_object_mut().unwrap().remove(REMOVAL);
        self.commit(store, next)
    }
}

/// One owner per puck. Stop the previous input before opening the local
/// selection screen. The Bluetooth stack still owns the actual bond.
#[derive(Default)]
pub struct Input(State);

impl Input {
    /// The local choice and the identity on the secure link must agree.
    pub fn begin(
        &mut self,
        selected: Identity,
        kind: Kind,
        peer: Peer,
        map: u8,
        descriptor: &[u8],
        now: u64,
    ) -> Option<Prompt> {
        if matches!(self.0, State::Connected(..)) {
            return None;
        }
        self.0 = State::Idle;
        let mode = match kind {
            Kind::Keyboard => Mode::Keyboard,
            Kind::Clicker => Mode::Learn,
        };
        let host = Host::open(selected, mode, peer, map, descriptor)?;
        let prompt = Prompt(Arc::new(()));
        self.0 = State::Setup(Review {
            prompt: prompt.0.clone(),
            identity: selected,
            token: peer.token,
            map,
            until: now.saturating_add(60_000),
            test: Test::Testing(Box::new(host)),
        });
        Some(prompt)
    }

    /// During setup the only possible output is a single learned usage.
    pub fn report(
        &mut self,
        peer: Peer,
        map: u8,
        id: u16,
        bytes: &[u8],
        now: u64,
    ) -> Option<Event> {
        let review = match &mut self.0 {
            State::Idle => return None,
            State::Connected(_, host) => return host.input(peer, map, id, bytes),
            State::Setup(review) => review,
        };
        if peer.token != review.token {
            return None;
        }
        if now >= review.until || !peer.trusted(review.identity) {
            self.0 = State::Idle;
            return None;
        }
        let Test::Testing(host) = &mut review.test else {
            return None;
        };
        match host.input(peer, map, id, bytes)? {
            Event::Learned(button) => {
                review.test = Test::Learned(button);
                Some(Event::Learned(button))
            }
            // Consume the first neutral-gated press locally. Never retain
            // or forward the user's key, its modifiers or a dial action.
            Event::Plain(_) | Event::Shortcut(_) => {
                review.test = Test::Keyboard;
                None
            }
            _ => None,
        }
    }

    pub fn keyboard_tested(&self) -> bool {
        matches!(&self.0, State::Setup(review) if matches!(review.test, Test::Keyboard))
    }

    /// Call once on local approval. Only a tested clicker takes an action.
    /// Reconnect through attach even after a successful save to require neutral.
    pub fn confirm(
        &mut self,
        prompt: Prompt,
        devices: &mut Devices,
        store: &impl Store,
        peer: Peer,
        action: Option<u16>,
        now: u64,
    ) -> Result<()> {
        const INVALID: &str = "Select the input again.";
        let review = match mem::take(&mut self.0) {
            State::Setup(review) if Arc::ptr_eq(&review.prompt, &prompt.0) => review,
            other => {
                self.0 = other;
                return Err(INVALID.into());
            }
        };
        if peer.token != review.token || !peer.trusted(review.identity) || now >= review.until {
            return Err(INVALID.into());
        }
        let use_as = match (review.test, action) {
            (Test::Keyboard, None) => Binding::Keyboard,
            (Test::Learned(button), Some(action)) if payload(action) != 0 => {
                Binding::Clicker { button, action }
            }
            _ => return Err(INVALID.into()),
        };
        let saved = Saved {
            kind: review.identity.kind,
            address: review.identity.address,
            map: review.map,
            use_as,
        };
        let mut next = devices.data.clone();
        if let Some(old) = saved_input(devices, store)?
            && old.identity() != saved.identity()
        {
            retire(&mut next, store, old.identity())?;
        }
        saved.write(devices, store, next)
    }

    /// A record cannot grant access to another role, report map or bond.
    pub fn attach(
        &mut self,
        devices: &Devices,
        store: &impl Store,
        peer: Peer,
        map: u8,
        descriptor: &[u8],
    ) -> Result<bool> {
        if !matches!(self.0, State::Idle) {
            return Ok(false);
        }
        let Some(saved) = saved_input(devices, store)? else {
            return Ok(false);
        };
        if map != saved.map {
            return Ok(false);
        }
        let selected = saved.identity();
        let mode = match saved.use_as {
            Binding::Keyboard => Mode::Keyboard,
            Binding::Clicker { button, action } => Mode::Clicker { button, action },
        };
        let Some(host) = Host::open(selected, mode, peer, map, descriptor) else {
            return Ok(false);
        };
        self.0 = State::Connected(peer.token, Box::new(host));
        Ok(true)
    }

    /// Cancel any review and forward any release to the original output.
    pub fn stop(&mut self) -> Option<Event> {
        match mem::take(&mut self.0) {
            State::Connected(token, mut host) => host.close(token),
            _ => None,
        }
    }

    pub fn disconnect(&mut self, token: LinkId) -> Option<Event> {
        let current = match &self.0 {
            State::Setup(review) => review.token,
            State::Connected(id, _) => *id,
            State::Idle => return None,
        };
        if current == token { self.stop() } else { None }
    }

    /// Retire in-memory authority first. Do not report Forget complete
    /// until both this write and the stack's own bond removal succeed.
    pub fn forget(
        &mut self,
        devices: &mut Devices,
        store: &impl Store,
        release: impl FnOnce(),
    ) -> Result<()> {
        if self.stop() == Some(Event::Release) {
            release();
        }
        let Some(old) = saved_input(devices, store)? else {
            return Ok(());
        };
        let mut next = devices.data.clone();
        retire(&mut next, store, old.identity())?;
        next.as_object_mut().unwrap().remove(ENTRY);
        devices.commit(store, next)
    }
}
