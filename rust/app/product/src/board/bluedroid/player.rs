//! Bluedroid handles exist only for one connection. Hold subscriptions
//! from that connection until the local save and security checks finish.
use super::*;
use crate::device::bluetooth::player::{Event, Player, Radio};
use hid_input::{output::Handles, player::Link};
use puck_profiles::devices::output::{Candidate, Target};
use sdk::OUTPUT;

pub(in crate::board) const MEDIA: Handles = Handles {
    value: 21,
    descriptor: 22,
};
pub(in crate::board) const NAV: Handles = Handles {
    value: 23,
    descriptor: 24,
};

#[derive(Default)]
pub(in crate::board) struct Adapter {
    token: Option<LinkId>,
    invitation: Option<u32>,
    peer: Option<Candidate>,
    approved: bool,
    authenticated: bool,
    trusted: bool,
    subscriptions: [Option<[u8; 2]>; 2],
    congested: bool,
}

impl Link for Adapter {
    fn trusted(&self, handle: u16, identity: Identity) -> bool {
        self.trusted
            && self
                .current()
                .is_some_and(|peer| peer.handle == handle && peer.identity == identity)
    }
    fn notify(&mut self, handle: u16, attribute: u16, value: u8) -> bool {
        let Some(peer) = self.current() else {
            return false;
        };
        self.trusted
            && !self.congested
            && peer.handle == handle
            && sdk::media_ble_notify(peer.token.get(), handle, attribute, value)
    }
}
impl Radio for Adapter {
    fn advertise(&mut self, invitation: u32, _: Target) -> bool {
        self.cancel();
        self.invitation = Some(invitation);
        self.begin(None)
    }
    fn stop_advertising(&mut self) {
        // A peripheral connection already stopped this one-shot advertisement.
        self.invitation = None;
    }
    fn approve(&mut self, peer: Candidate) -> bool {
        self.approved =
            self.current() == Some(peer) && sdk::media_ble_confirm(true, peer.token.get());
        self.approved
    }
    fn current(&self) -> Option<Candidate> {
        self.peer.filter(|p| OUTPUT.current(p.token))
    }
    fn cancel(&mut self) {
        OUTPUT.end();
        if self.token.is_some() {
            sdk::media_ble_stop(true)
        }
        *self = Self::default();
    }
    fn remove(&mut self, id: Identity) -> bool {
        self.cancel();
        sdk::remove(id)
    }
}

impl Adapter {
    pub(in crate::board) fn restore(&mut self, id: Identity) {
        if self.token.is_none() && sdk::bonded(id) {
            self.approved = true;
            self.begin(Some(id));
        }
    }
    fn begin(&mut self, expected: Option<Identity>) -> bool {
        let Some(token) = OUTPUT.begin() else {
            return false;
        };
        self.token = Some(token);
        let address = expected
            .as_ref()
            .map_or(std::ptr::null(), |id| id.address.as_ptr());
        // SAFETY: the optional six-byte filter is copied during this call.
        if unsafe {
            sdk::media_ble_advertise(token.get(), address, expected.map_or(0, |id| id.kind))
        } {
            true
        } else {
            self.cancel();
            false
        }
    }

    pub(in crate::board) fn poll(&mut self, player: &mut Player, now: u64) {
        let Some(token) = self.token else { return };
        if self.step(player, token, now).is_err() {
            player.receive(Event::Overflow, self, now);
        }
    }
    fn step(
        &mut self,
        player: &mut Player,
        token: LinkId,
        now: u64,
    ) -> std::result::Result<(), ()> {
        if !OUTPUT.current(token) {
            return Err(());
        }
        if self.approved && self.authenticated && !self.trusted {
            let mut peer = self.current().ok_or(())?;
            let stable = sdk::resolve(peer.identity).ok_or(())?;
            if stable != peer.identity {
                if !player.resolve(peer, stable) {
                    return Err(());
                }
                peer.identity = stable;
                self.peer = Some(peer);
            }
            self.trusted = true;
            let event = if player.connected() {
                Event::Security(token, true)
            } else {
                Event::Secured(peer)
            };
            if !player.receive(event, self, now) {
                return Err(());
            }
        }
        if self.trusted && player.connected() && !self.congested {
            for (i, handle) in [MEDIA.descriptor, NAV.descriptor].into_iter().enumerate() {
                if let Some(bytes) = self.subscriptions[i].take() {
                    player.receive(Event::Descriptor(token, handle, bytes), self, now);
                }
            }
        }
        let Some(callback) = OUTPUT.pop(token)? else {
            return Ok(());
        };
        let event = match callback {
            Callback::Connected(handle, identity) => {
                let peer = Candidate {
                    token,
                    handle,
                    identity,
                };
                self.peer = Some(peer);
                if self.invitation.is_some() {
                    return Ok(());
                }
                Event::Connected(peer, true)
            }
            Callback::Prompt(method) => Event::Challenge(
                self.invitation.ok_or(())?,
                self.current().ok_or(())?,
                method,
            ),
            Callback::Authenticated => {
                self.authenticated = true;
                let Some(invite) = self.invitation else {
                    return Ok(());
                };
                Event::Challenge(invite, self.current().ok_or(())?, Method::NoCode)
            }
            Callback::Subscription(handle, bytes) => {
                let i = if handle == MEDIA.descriptor {
                    0
                } else if handle == NAV.descriptor {
                    1
                } else {
                    return Err(());
                };
                self.subscriptions[i] = Some(bytes);
                return Ok(());
            }
            Callback::Blocked(blocked) => {
                self.congested = blocked;
                if !player.connected() {
                    return Ok(());
                }
                Event::Congestion(token, blocked)
            }
            _ => return Err(()),
        };
        if player.receive(event, self, now) {
            Ok(())
        } else {
            Err(())
        }
    }
}
