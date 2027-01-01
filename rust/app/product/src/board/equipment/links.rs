//! Only the room can start a worker or change its subscription. The queue
//! and driver outlive any one equipment pairing or Wi-Fi lease.
use super::{Endpoint, Link, Subscription};
use crate::board::{Room, local};
use crate::prelude::*;
use puck_controller::live;

// Keep the samples off the room task's stack. Cast is allocated on demand.
#[derive(Default)]
pub(in crate::board) struct Links([Option<Box<Link>>; Endpoint::ALL.len()]);

impl Links {
    pub fn start(&mut self, id: Endpoint) -> Result<&mut Link> {
        let slot = &mut self.0[id as usize];
        match slot {
            Some(link) => Ok(link),
            None => Ok(slot.insert(Box::new(Link::start(id)?))),
        }
    }
    pub fn get(&self, id: Endpoint) -> Option<&Link> {
        self.0[id as usize].as_deref()
    }
    pub fn get_mut(&mut self, id: Endpoint) -> Option<&mut Link> {
        self.0[id as usize].as_deref_mut()
    }
    pub fn values(&self) -> impl Iterator<Item = &Link> {
        self.0.iter().filter_map(Option::as_deref)
    }
    pub fn disconnect(&mut self) {
        for link in self.0.iter_mut().flatten() {
            link.configure(Subscription::Offline, false);
        }
    }
}

impl Room {
    pub(in crate::board) fn connect_equipment(&mut self) -> Result<()> {
        use Endpoint::*;
        for id in [Discovery, Denon, Shield, Tv] {
            self.devices.start(id)?;
        }
        self.bind_all();
        if self.devices.get(Assistant).is_none() {
            self.start_assistant().map_err(|p| p.message)?;
        }
        Ok(())
    }

    pub(in crate::board) fn bind_all(&mut self) {
        for id in Endpoint::ALL {
            if self.devices.get(id).is_some() {
                self.bind(id);
            }
        }
    }

    pub(in crate::board) fn bind(&mut self, id: Endpoint) {
        if matches!(id, Endpoint::Tv | Endpoint::Denon | Endpoint::Shield) {
            self.routes.clear();
        }
        if self
            .pairings
            .attempt
            .as_ref()
            .is_some_and(|a| a.pending() && a.device == id)
        {
            self.cancel_attempt();
        }
        self.editor_generation += 1;
        match id {
            Endpoint::Assistant => {
                self.dial.observe_switches(&mut [], 0, now());
            }
            Endpoint::Denon => {
                self.dial.cancel_level(now());
                self.pending.receipts.level = live::Outcome::None;
                self.level_evidence = Default::default();
                self.capture.finish();
            }
            Endpoint::Shield => self.pairings.shield_prompt = Default::default(),
            _ => {}
        }
        let subscription = match id {
            Endpoint::Assistant => self.assistant_config(),
            Endpoint::Cast | Endpoint::Discovery => Subscription::Offline,
            Endpoint::Denon | Endpoint::Tv | Endpoint::Shield => {
                self.settings.saved.subscription(id, local)
            }
        };
        if let Some(link) = self.devices.get_mut(id) {
            link.configure(subscription, self.watch);
            self.recovery.bind(now(), id, link.linked());
        }
    }
}
