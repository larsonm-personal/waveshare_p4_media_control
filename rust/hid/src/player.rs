//! One characteristic on one bonded output connection. A link token is
//! never a raw connection handle. Assign a new token after every reconnect.
use super::{
    Identity, MEDIA_ID, NAVIGATION_ID,
    media_keys::{self, LinkId, Report},
};

#[derive(Debug, Clone, Copy)]
pub enum Event {
    Disconnect(u16),
    Subscribe {
        handle: u16,
        attribute: u16,
        enabled: bool,
    },
    Encryption {
        handle: u16,
        ok: bool,
    },
    Resolved(u16),
}

pub trait Link {
    /// Check peripheral role, encryption, bond and saved peer identity.
    fn trusted(&self, handle: u16, peer: Identity) -> bool;
    fn notify(&mut self, handle: u16, attribute: u16, value: u8) -> bool;
}

pub struct Player {
    token: LinkId,
    connection: Option<u16>,
    input: u16,
    identity: Identity,
    id: u8,
    subscribed: bool,
    primed: bool,
    held: bool,
}
impl Player {
    pub fn new(token: LinkId, connection: u16, input: u16, identity: Identity, id: u8) -> Self {
        Self {
            token,
            connection: Some(connection),
            input,
            identity,
            id,
            subscribed: false,
            primed: false,
            held: false,
        }
    }
    pub fn ready(&self) -> Option<LinkId> {
        self.primed.then_some(self.token)
    }
    pub fn event(&mut self, link: &mut impl Link, event: Event) {
        let Some(connection) = self.connection else {
            return;
        };
        match event {
            Event::Disconnect(h) if h == connection => {
                self.connection = None;
                self.subscribed = false;
                self.primed = false;
                return;
            }
            Event::Subscribe {
                handle,
                attribute,
                enabled,
            } if handle == connection && attribute == self.input => self.subscribed = enabled,
            Event::Encryption { handle, ok } if handle == connection => {
                if !ok {
                    self.primed = false;
                    return;
                }
            }
            Event::Resolved(h) if h == connection => {}
            _ => return,
        }
        if !self.subscribed || !link.trusted(connection, self.identity) {
            self.primed = false;
        } else if !self.primed {
            self.primed = link.notify(connection, self.input, 0);
            self.held = false;
        }
    }
    pub(super) fn release(&mut self, link: &mut impl Link) {
        if self.held {
            self.send(link, self.id, self.token, 0);
        }
    }

    pub fn media(&mut self, link: &mut impl Link, report: Report) -> bool {
        let value = media_keys::payload(report.usage);
        if value == 0 && report.usage != media_keys::UP {
            return false;
        }
        self.send(link, MEDIA_ID, report.link, value)
    }
    pub fn navigation(&mut self, link: &mut impl Link, report: Report) -> bool {
        let Ok(value) = u8::try_from(report.usage) else {
            return false;
        };
        if value != 0 && !media_keys::navigation_key(value) {
            return false;
        }
        self.send(link, NAVIGATION_ID, report.link, value)
    }
    fn send(&mut self, link: &mut impl Link, id: u8, destination: LinkId, value: u8) -> bool {
        let Some(handle) = self.connection else {
            return false;
        };
        if id != self.id || Some(destination) != self.ready() {
            return false;
        }
        self.primed = link.trusted(handle, self.identity) && link.notify(handle, self.input, value);
        self.held = self.primed && value != 0;
        self.primed
    }
}
