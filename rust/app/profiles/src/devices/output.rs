//! One output selected locally after stack pairing. The adapter owns
//! advertising, the negotiated prompt, bond removal and live link facts.
//! This owner keeps one GATT server across all selections and reconnects.
use super::{Devices, SECRETS, Secret, Store};
use crate::prelude::*;
use hid_input::{
    Identity,
    media_keys::LinkId,
    output::{Handles, Server},
    player::Link,
};
use serde::Deserialize;
use std::sync::Arc;

const ENTRY: &str = "hid_output";
const CONTEXT: &str = "selected-output/v1";
const INVALID: &str = "Review the player again.";
const WINDOW: u64 = 60_000;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Phone,
    Shield,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Saved {
    target: Target,
    kind: u8,
    address: [u8; 6],
}

impl Saved {
    fn load(devices: &Devices, store: &impl Store) -> Result<Option<Self>> {
        const BAD: &str = "Invalid player record.";
        let Some(record) = devices.data.get(ENTRY) else {
            return Ok(None);
        };
        let clear = store.open(SECRETS, CONTEXT, record.as_str().ok_or(BAD)?, 128)?;
        serde_json::from_str(&clear)
            .map(Some)
            .map_err(|_| BAD.into())
    }

    fn identity(self) -> Identity {
        Identity {
            kind: self.kind,
            address: self.address,
        }
    }
}

/// The stack must supply a fresh token for each physical connection,
/// even if it reuses the last handle for the same resolved address.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub token: LinkId,
    pub handle: u16,
    pub identity: Identity,
}

pub struct Invite(Arc<()>);
pub struct Prompt(Arc<()>);

enum Step {
    Advertise(Target),
    Review(Target, Candidate),
    Forget,
}

struct Dialog {
    ticket: Arc<()>,
    until: u64,
    step: Step,
}

pub struct Output {
    server: Server,
    selected: Option<Saved>,
    dialog: Option<Dialog>,
}

impl Output {
    pub fn open(
        devices: &Devices,
        store: &impl Store,
        media: Handles,
        navigation: Option<Handles>,
    ) -> Result<Self> {
        let server = Server::unselected(media, navigation).ok_or("Invalid player handles.")?;
        let mut output = Self {
            server,
            selected: None,
            dialog: None,
        };
        if let Some(saved) = Saved::load(devices, store)? {
            output.select(saved);
        }
        Ok(output)
    }

    fn select(&mut self, saved: Saved) {
        self.selected = Some(saved);
        match saved.target {
            Target::Phone => self.server.select_media_only(saved.identity()),
            Target::Shield => self.server.select(saved.identity()),
        }
    }

    pub fn selected(&self) -> Option<(Target, Identity)> {
        self.selected.map(|saved| (saved.target, saved.identity()))
    }

    pub fn channels(&self) -> Option<(Option<LinkId>, Option<LinkId>)> {
        self.selected?;
        Some((self.server.media(), self.server.navigation()))
    }

    /// Initial selection sends nothing. A fresh connection must resolve,
    /// authenticate and subscribe before the server can publish a report.
    pub fn server(&mut self, target: Target) -> Option<&mut Server> {
        (self.selected?.target == target).then_some(&mut self.server)
    }

    fn start(&mut self, step: Step, until: u64) -> Arc<()> {
        let ticket = Arc::new(());
        self.dialog = Some(Dialog {
            ticket: ticket.clone(),
            until,
            step,
        });
        ticket
    }

    /// Require a separate Forget confirmation before changing players.
    pub fn begin(&mut self, target: Target, now: u64) -> Option<Invite> {
        if self.selected.is_some() {
            return None;
        }
        Some(Invite(
            self.start(Step::Advertise(target), now.saturating_add(WINDOW)),
        ))
    }

    pub fn advertising(&self, now: u64) -> bool {
        self.dialog
            .as_ref()
            .is_some_and(|d| matches!(d.step, Step::Advertise(_)) && now < d.until)
    }

    /// A stack callback may stop advertising and open review only for
    /// the current invitation. It cannot confirm its own selection.
    pub fn review(
        &mut self,
        invite: &Invite,
        peer: Candidate,
        link: &impl Link,
        now: u64,
    ) -> Option<Prompt> {
        let dialog = self.dialog.as_ref()?;
        let Step::Advertise(target) = dialog.step else {
            return None;
        };
        if now >= dialog.until
            || !Arc::ptr_eq(&invite.0, &dialog.ticket)
            || !link.trusted(peer.handle, peer.identity)
        {
            return None;
        }
        Some(Prompt(self.start(Step::Review(target, peer), dialog.until)))
    }

    /// Local cancellation, loss of the reviewed connection or sleep.
    pub fn cancel(&mut self) {
        self.dialog = None;
    }

    fn take(&mut self, prompt: Prompt, now: u64) -> Result<Step> {
        let dialog = self.dialog.as_ref().ok_or(INVALID)?;
        if !Arc::ptr_eq(&dialog.ticket, &prompt.0) {
            return Err(INVALID.into());
        }
        let dialog = self.dialog.take().unwrap();
        (now < dialog.until)
            .then_some(dialog.step)
            .ok_or_else(|| INVALID.into())
    }

    pub fn confirm(
        &mut self,
        prompt: Prompt,
        devices: &mut Devices,
        store: &impl Store,
        peer: Candidate,
        link: &impl Link,
        now: u64,
    ) -> Result<()> {
        let Step::Review(target, expected) = self.take(prompt, now)? else {
            return Err(INVALID.into());
        };
        if peer != expected
            || !link.trusted(peer.handle, peer.identity)
            || devices.data.get(ENTRY).is_some()
        {
            return Err(INVALID.into());
        }
        let saved = Saved {
            target,
            kind: peer.identity.kind,
            address: peer.identity.address,
        };
        let value = Secret::new(serde_json::to_string(&saved).map_err(|_| INVALID)?);
        let sealed = store.seal(SECRETS, CONTEXT, &value)?;
        devices.replace(store, ENTRY, json!(sealed))?;
        self.select(saved);
        Ok(())
    }

    pub fn review_forget(&mut self, now: u64) -> Option<Prompt> {
        self.selected?;
        Some(Prompt(self.start(Step::Forget, now.saturating_add(WINDOW))))
    }

    /// Release held keys on live channels, then revoke even if persistence
    /// fails. The adapter must remove the returned stack bond separately.
    pub fn forget(
        &mut self,
        prompt: Prompt,
        devices: &mut Devices,
        store: &impl Store,
        link: &mut impl Link,
        now: u64,
    ) -> Result<Identity> {
        if !matches!(self.take(prompt, now)?, Step::Forget) {
            return Err(INVALID.into());
        }
        let saved = self.selected.ok_or(INVALID)?;
        self.server.retire(link);
        if Saved::load(devices, store)? != Some(saved) {
            return Err(INVALID.into());
        }
        let mut next = devices.data.clone();
        next.as_object_mut().unwrap().remove(ENTRY);
        devices.commit(store, next)?;
        self.selected = None;
        Ok(saved.identity())
    }
}
