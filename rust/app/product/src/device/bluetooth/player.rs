//! One selected player. The controller owns invitations and the live GATT
//! server. The transport owns pairing, resolved identities and notifications.
use super::pairing::Method;
use hid_input::{
    Identity,
    media_keys::{LinkId, Report},
    output::{Connection, Handles},
    player::Link,
};
use puck_profiles::{
    Store,
    devices::{
        Devices,
        output::{Candidate, Invite, Output, Prompt, Target},
    },
};

#[cfg(all(test, feature = "hid-trial"))]
mod tests;

/// Only the transport can supply current peripheral security facts.
/// A reused stack handle must have a new Candidate token.
pub trait Radio: Link {
    fn advertise(&mut self, invitation: u32, target: Target) -> bool;
    fn stop_advertising(&mut self);
    fn approve(&mut self, peer: Candidate) -> bool;
    fn current(&self) -> Option<Candidate>;
    fn cancel(&mut self);
    fn remove(&mut self, identity: Identity) -> bool;
}

pub enum Page {
    Closed,
    Choose,
    Advertising(Target, Invite),
    Challenge(Target, Invite, Candidate, Method),
    Waiting(Target, Invite, Candidate, Method),
    Review(Target, Candidate, Prompt),
    Status,
    Forget(Prompt),
    Failed(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Selected,
    Disconnected,
    Blocked,
    Ready,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Channels {
    pub status: Status,
    pub media: Option<LinkId>,
    pub navigation: Option<LinkId>,
}

pub enum Event {
    Challenge(u32, Candidate, Method),
    Secured(Candidate),
    Connected(Candidate, bool),
    Security(LinkId, bool),
    Descriptor(LinkId, u16, [u8; 2]),
    Congestion(LinkId, bool),
    Lost(LinkId),
    Overflow,
}

pub struct Player {
    output: Output,
    active: Option<(Candidate, Connection)>,
    disconnected: bool,
    last_token: u16,
    invitation: u32,
    until: u64,
    page: Page,
}

impl Player {
    pub fn load(
        devices: &Devices,
        store: &impl Store,
        media: Handles,
        nav: Handles,
    ) -> Result<Self, String> {
        Ok(Self {
            output: Output::open(devices, store, media, Some(nav))?,
            active: None,
            disconnected: false,
            last_token: 0,
            invitation: 0,
            until: 0,
            page: Page::Closed,
        })
    }

    // The SDK can supply an identity address only after authentication.
    // Tie this replacement to the locally approved connection and handle.
    #[cfg(any(test, feature = "board-ble"))]
    pub(crate) fn resolve(&mut self, original: Candidate, stable: Identity) -> bool {
        if let Page::Waiting(_, _, peer, _) = &mut self.page
            && *peer == original
        {
            peer.identity = stable;
            return true;
        }
        false
    }

    pub fn identity(&self) -> Option<Identity> {
        self.output.selected().map(|(_, identity)| identity)
    }

    pub fn target(&self) -> Option<Target> {
        self.output.selected().map(|(target, _)| target)
    }

    pub fn channels(&self) -> Option<Channels> {
        let (media, navigation) = self.output.channels()?;
        let status = if media.is_some() || navigation.is_some() {
            Status::Ready
        } else if self.active.is_some() {
            Status::Blocked
        } else if self.disconnected {
            Status::Disconnected
        } else {
            Status::Selected
        };
        Some(Channels {
            status,
            media,
            navigation,
        })
    }

    pub fn send(&mut self, radio: &mut impl Radio, target: Target, report: Report) -> bool {
        let Some((peer, _)) = self.active else {
            return false;
        };
        if radio.current() != Some(peer) {
            self.disconnect();
            return false;
        }
        self.output
            .server(target)
            .is_some_and(|s| s.send(radio, report))
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    pub fn seconds(&self, now: u64) -> u64 {
        self.until.saturating_sub(now).div_ceil(1000)
    }

    pub fn open(&mut self, now: u64) {
        if !matches!(self.page, Page::Closed) {
            return;
        }
        self.page = if self.target().is_some() {
            Page::Status
        } else {
            Page::Choose
        };
        self.until = now.saturating_add(90_000);
    }

    fn close(&mut self, radio: &mut impl Radio) {
        self.output.cancel();
        if self.target().is_none() {
            radio.cancel();
        }
        self.page = Page::Closed;
    }

    fn fail(&mut self, radio: &mut impl Radio, now: u64, text: &'static str) {
        self.close(radio);
        self.page = Page::Failed(text);
        self.until = now.saturating_add(30_000);
    }

    pub fn expire(&mut self, radio: &mut impl Radio, now: u64) -> bool {
        if matches!(self.page, Page::Closed) || now < self.until {
            return false;
        }
        match self.page {
            Page::Advertising(..) | Page::Challenge(..) | Page::Waiting(..) | Page::Review(..) => {
                self.fail(radio, now, "Pairing timed out")
            }
            _ => self.close(radio),
        }
        true
    }

    /// Called only by the local panel. Returns true for a profile write.
    pub fn tap(
        &mut self,
        button: usize,
        devices: &mut Devices,
        store: &impl Store,
        radio: &mut impl Radio,
        now: u64,
    ) -> bool {
        if self.expire(radio, now) {
            return false;
        }
        if button == 0 {
            self.close(radio);
            return false;
        }
        let page = std::mem::replace(&mut self.page, Page::Closed);
        match (page, button) {
            (Page::Choose, 1 | 2) => {
                let target = if button == 1 {
                    Target::Phone
                } else {
                    Target::Shield
                };
                self.invitation = self.invitation.wrapping_add(1);
                if let Some(invite) = self.output.begin(target, now)
                    && radio.advertise(self.invitation, target)
                {
                    self.until = now.saturating_add(60_000);
                    self.page = Page::Advertising(target, invite);
                } else {
                    self.fail(radio, now, "Cannot advertise");
                }
            }
            (Page::Challenge(target, invite, peer, method), 1) => {
                if radio.current() == Some(peer) && radio.approve(peer) {
                    self.page = Page::Waiting(target, invite, peer, method);
                } else {
                    self.fail(radio, now, "Connection lost");
                }
            }
            (Page::Review(_, peer, prompt), 1) => {
                if radio.current() == Some(peer)
                    && self
                        .output
                        .confirm(prompt, devices, store, peer, radio, now)
                        .is_ok()
                {
                    self.disconnected = false;
                    self.connect(peer, true);
                    self.security(radio, peer.token, true);
                    self.open(now);
                    return true;
                }
                self.fail(radio, now, "Player not saved");
            }
            (Page::Status, 2) => {
                if let Some(prompt) = self.output.review_forget(now) {
                    self.page = Page::Forget(prompt);
                    self.until = now.saturating_add(60_000);
                }
            }
            (Page::Forget(prompt), 1) => {
                let Some((target, identity)) = self.output.selected() else {
                    return false;
                };
                // Retire subscriptions first. On a refused removal keep the
                // private selection and require another explicit Forget.
                if self
                    .active
                    .is_some_and(|(peer, _)| radio.current() != Some(peer))
                {
                    self.disconnect();
                }
                if let Some(server) = self.output.server(target) {
                    server.retire(radio);
                }
                self.active = None;
                self.disconnected = true;
                if radio.remove(identity)
                    && self
                        .output
                        .forget(prompt, devices, store, radio, now)
                        .is_ok()
                {
                    self.open(now);
                    return true;
                }
                self.fail(radio, now, "Retry Forget");
            }
            (page, _) => self.page = page,
        }
        false
    }

    fn connect(&mut self, peer: Candidate, peripheral: bool) -> bool {
        let Some((target, selected)) = self.output.selected() else {
            return false;
        };
        if selected != peer.identity || self.active.is_some() || peer.token.get() <= self.last_token
        {
            return false;
        }
        let Some(connection) = self
            .output
            .server(target)
            .and_then(|s| s.connect(peer.handle, peripheral))
        else {
            return false;
        };
        self.last_token = peer.token.get();
        self.active = Some((peer, connection));
        true
    }

    pub fn connected(&self) -> bool {
        self.active.is_some()
    }

    /// Release any held report before this call. Retain the selection and
    /// token history, but no live subscription or invitation.
    pub fn suspend(&mut self, radio: &mut impl Radio) {
        self.disconnect();
        self.close(radio);
        radio.cancel();
    }

    fn disconnect(&mut self) {
        if let Some((_, connection)) = self.active.take()
            && let Some(target) = self.target()
            && let Some(server) = self.output.server(target)
        {
            server.disconnect(connection);
            self.disconnected = true;
        }
    }

    fn channel(&mut self, token: LinkId) -> Option<(&mut hid_input::output::Server, Connection)> {
        let (peer, connection) = self.active?;
        if token != peer.token {
            return None;
        }
        let target = self.target()?;
        Some((self.output.server(target)?, connection))
    }

    fn security(&mut self, radio: &mut impl Radio, token: LinkId, encrypted: bool) -> bool {
        let Some((server, conn)) = self.channel(token) else {
            return false;
        };
        server.security(radio, conn, encrypted);
        true
    }

    /// Acknowledges a consumed event, not readiness. Only the server can
    /// publish a live channel token after its neutral notification succeeds.
    pub fn receive(&mut self, event: Event, radio: &mut impl Radio, now: u64) -> bool {
        self.expire(radio, now);
        // The stack can reuse a handle for the same bonded player before
        // the room processes a queued descriptor write. Retire that interval
        // without priming a channel on the replacement connection.
        if !matches!(event, Event::Lost(_) | Event::Overflow)
            && self
                .active
                .is_some_and(|(peer, _)| radio.current() != Some(peer))
        {
            self.disconnect();
        }
        match event {
            Event::Challenge(epoch, peer, method) => {
                if self.invitation != epoch
                    || !self.output.advertising(now)
                    || peer.token.get() <= self.last_token
                {
                    return false;
                }
                if !matches!(self.page, Page::Advertising(..))
                    || radio.current() != Some(peer)
                    || (!matches!(method, Method::NoCode) && method.digits().is_none())
                {
                    self.fail(radio, now, "Check pairing request");
                    return false;
                }
                radio.stop_advertising();
                if let Page::Advertising(target, invite) =
                    std::mem::replace(&mut self.page, Page::Closed)
                {
                    self.page = Page::Challenge(target, invite, peer, method);
                }
            }
            Event::Secured(peer) => {
                let Page::Waiting(target, ref invite, expected, _) = self.page else {
                    return false;
                };
                if peer == expected
                    && radio.current() == Some(peer)
                    && let Some(prompt) = self.output.review(invite, peer, radio, now)
                {
                    self.page = Page::Review(target, peer, prompt);
                } else {
                    self.fail(radio, now, "Cannot verify player");
                    return false;
                }
            }
            Event::Connected(peer, peripheral) => {
                return radio.current() == Some(peer) && self.connect(peer, peripheral);
            }
            Event::Security(token, encrypted) => {
                if let Page::Review(_, peer, _) = self.page
                    && token == peer.token
                    && (!encrypted
                        || radio.current() != Some(peer)
                        || !radio.trusted(peer.handle, peer.identity))
                {
                    self.fail(radio, now, "Connection lost");
                    return true;
                }
                return self.security(radio, token, encrypted);
            }
            Event::Congestion(token, blocked) => {
                let Some((server, conn)) = self.channel(token) else {
                    return false;
                };
                server.congestion(radio, conn, blocked);
            }
            Event::Descriptor(token, handle, value) => {
                let Some((server, conn)) = self.channel(token) else {
                    return false;
                };
                return server.subscribe(radio, conn, handle, &value);
            }
            Event::Lost(token) => match self.page {
                Page::Challenge(_, _, peer, _)
                | Page::Waiting(_, _, peer, _)
                | Page::Review(_, peer, _)
                    if peer.token == token =>
                {
                    self.fail(radio, now, "Connection lost")
                }
                _ if self.active.is_some_and(|(peer, _)| peer.token == token) => self.disconnect(),
                _ => return false,
            },
            Event::Overflow => {
                self.disconnect();
                if self.target().is_none() && !matches!(self.page, Page::Closed) {
                    self.fail(radio, now, "Connection interrupted");
                }
                radio.cancel();
            }
        }
        true
    }
}
