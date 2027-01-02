//! Isolated, bounded callback cable for the player peripheral. It has no
//! button commands. The local dial alone can start advertising and approve.
use super::super::WAKE;
use crate::device::bluetooth::{
    pairing::Method,
    player::{Event, Player, Radio, Status},
};
use hid_input::{Identity, media_keys::LinkId, output::Handles, player::Link};
use puck_profiles::{
    Secret,
    devices::output::{Candidate, Target},
};
use std::sync::Mutex;

pub(in crate::board) const MEDIA: Handles = Handles {
    value: 21,
    descriptor: 22,
};
pub(in crate::board) const NAV: Handles = Handles {
    value: 23,
    descriptor: 24,
};

enum Callback {
    Offer(u32, Candidate, Method),
    Paired(Candidate, u8),
    Connect(Candidate, bool),
    Security(Candidate, u8),
    Write(LinkId, u16, [u8; 2]),
    Congestion(LinkId, bool),
    Lost(LinkId),
    DropNext(LinkId),
    Overflow,
}

static NEXT: Mutex<Option<Callback>> = Mutex::new(None);

pub(in crate::board) fn discard() {
    NEXT.lock().unwrap().take();
}

pub(in crate::board) fn accept(packet: &[u8]) -> bool {
    let [0, b'P', op, token, id, body @ ..] = packet else {
        return false;
    };
    let Some(token) = LinkId::new(u16::from(*token)) else {
        return true;
    };
    let peer = Candidate {
        token,
        identity: Identity {
            kind: 1,
            address: [*id; 6],
        },
        // Exercise rapid reuse of the very same stack handle.
        handle: 5,
    };
    let callback = match (*op, body) {
        (1, [a, b, c, d, style, x, y, z]) => {
            let code = Secret::new(u32::from_le_bytes([*x, *y, *z, 0]));
            let method = match style {
                0 => Method::NoCode,
                1 => Method::Display(code),
                2 => Method::Compare(code),
                _ => return true,
            };
            Callback::Offer(u32::from_le_bytes([*a, *b, *c, *d]), peer, method)
        }
        (2, [flags]) => Callback::Paired(peer, *flags),
        (3, [role]) => Callback::Connect(peer, *role == 1),
        (4, [flags]) => Callback::Security(peer, *flags),
        (5, [lo, hi, a, b]) => Callback::Write(token, u16::from_le_bytes([*lo, *hi]), [*a, *b]),
        (6, [blocked]) => Callback::Congestion(token, *blocked != 0),
        (7, []) => Callback::Lost(token),
        (8, []) => Callback::DropNext(token),
        _ => return true,
    };
    let mut next = NEXT.lock().unwrap();
    *next = Some(if next.is_some() {
        Callback::Overflow
    } else {
        callback
    });
    drop(next);
    WAKE.signal();
    true
}

#[derive(Default)]
pub(in crate::board) struct Adapter {
    invitation: Option<u32>,
    peer: Option<Candidate>,
    approved: bool,
    trusted: bool,
    drop_next: bool,
}

impl Link for Adapter {
    fn trusted(&self, handle: u16, identity: Identity) -> bool {
        self.trusted
            && self
                .peer
                .is_some_and(|p| p.handle == handle && p.identity == identity)
    }
    fn notify(&mut self, handle: u16, attribute: u16, value: u8) -> bool {
        if !self.trusted || !self.peer.is_some_and(|p| p.handle == handle) {
            return false;
        }
        let delivered = !std::mem::take(&mut self.drop_next);
        println!("Player report {attribute} {value} {delivered}");
        delivered
    }
}

impl Radio for Adapter {
    fn advertise(&mut self, invitation: u32, _: Target) -> bool {
        self.cancel();
        self.invitation = Some(invitation);
        true
    }
    fn stop_advertising(&mut self) {
        self.invitation = None;
    }
    fn approve(&mut self, peer: Candidate) -> bool {
        self.approved = self.peer == Some(peer);
        self.approved
    }
    fn current(&self) -> Option<Candidate> {
        self.peer
    }
    fn cancel(&mut self) {
        *self = Self::default();
    }
    fn remove(&mut self, identity: Identity) -> bool {
        self.cancel();
        super::radio::remove(identity)
    }
}

impl Adapter {
    pub(in crate::board) fn poll(&mut self, player: &mut Player, now: u64) {
        let Some(callback) = NEXT.lock().unwrap().take() else {
            return;
        };
        // Pairing callbacks stay private, even on this test cable.
        let event = match callback {
            Callback::Offer(epoch, peer, method) => {
                if self.invitation == Some(epoch) {
                    self.peer = Some(peer);
                    player.receive(Event::Challenge(epoch, peer, method), self, now);
                }
                return;
            }
            Callback::Paired(peer, flags) => {
                if self.approved {
                    self.approved = false;
                    self.trusted = self.peer == Some(peer) && flags == 7;
                    player.receive(Event::Secured(peer), self, now);
                }
                return;
            }
            Callback::Connect(peer, peripheral) => {
                if self.peer.is_some() {
                    self.trace(player, false);
                    return;
                }
                self.peer = Some(peer);
                if !player.receive(Event::Connected(peer, peripheral), self, now) {
                    self.peer = None;
                    self.trace(player, false);
                } else {
                    self.trace(player, true);
                }
                return;
            }
            Callback::Security(peer, flags) => {
                if self.peer.is_some_and(|p| p.token == peer.token) {
                    self.trusted = self.peer == Some(peer) && flags == 7;
                }
                Event::Security(peer.token, self.trusted)
            }
            Callback::Write(token, handle, bytes) => Event::Descriptor(token, handle, bytes),
            Callback::Congestion(token, blocked) => Event::Congestion(token, blocked),
            Callback::Lost(token) => {
                if self.peer.is_some_and(|p| p.token == token) {
                    self.cancel();
                }
                Event::Lost(token)
            }
            Callback::DropNext(token) => {
                let current = self.peer.is_some_and(|p| p.token == token);
                if current {
                    self.drop_next = true;
                }
                self.trace(player, current);
                return;
            }
            Callback::Overflow => Event::Overflow,
        };
        let accepted = player.receive(event, self, now);
        self.trace(player, accepted);
    }

    fn trace(&self, player: &Player, accepted: bool) {
        let (state, mask) = match player.channels() {
            None => ("empty", 0),
            Some(c) => {
                let state = match c.status {
                    Status::Selected => "selected",
                    Status::Disconnected => "disconnected",
                    Status::Blocked => "blocked",
                    Status::Ready => "ready",
                };
                (
                    state,
                    u8::from(c.media.is_some()) | (u8::from(c.navigation.is_some()) << 1),
                )
            }
        };
        println!("Player trial {accepted} {state} {mask}");
    }
}
