//! Three simulated identities. The comparison codes never reach a radio.
use super::{Key, LinkId, NEXT, PLAY_PAUSE, PREVIOUS, Scene, UP};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Peer {
    #[default]
    None,
    Phone,
    Shield,
    Clicker,
}
use Peer::{Clicker, Phone, Shield};

impl Peer {
    // Rehearsal media links are stable across reconnects. Navigation
    // subscriptions have separate, short-lived IDs.
    pub(super) fn media_link(self) -> Option<LinkId> {
        match self {
            Phone => LinkId::new(1),
            Shield => LinkId::new(2),
            Clicker | Self::None => None,
        }
    }

    pub(super) fn from_media(link: LinkId) -> Option<(Self, Scene)> {
        if Phone.media_link() == Some(link) {
            Some((Phone, Scene::Phone))
        } else if Shield.media_link() == Some(link) {
            Some((Shield, Scene::Shield))
        } else {
            None
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Phone => "Phone",
            Shield => "Shield",
            Clicker => "Clicker",
            Self::None => "None",
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Bond {
    #[default]
    Missing,
    Saved,
    Offline,
}
use Bond::{Missing, Offline, Saved};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Page {
    Closed,
    #[default]
    Devices,
    Discover,
    Compare,
    Scan,
    Test,
    Details,
    Forget,
}

#[derive(Clone, Copy)]
pub(super) struct Pairing {
    pub page: Page,
    pub peer: Peer,
    pub physical: u16,
    pub action: u16,
    pub status: &'static str,
    bonds: [Bond; 4],
    matches: bool,
    expires: u64,
}

const PROMPT: &str = "Choose a device";
const WINDOW: u64 = 60_000;

impl Default for Pairing {
    fn default() -> Self {
        Self {
            page: Page::Devices,
            peer: Peer::None,
            physical: UP,
            action: PLAY_PAUSE,
            status: PROMPT,
            bonds: [Missing; 4],
            matches: false,
            expires: 0,
        }
    }
}

impl Pairing {
    pub fn bond(&self, peer: Peer) -> Bond {
        self.bonds[peer as usize]
    }
    pub fn linked(&self, peer: Peer) -> bool {
        self.bond(peer) == Saved
    }
    pub fn open(&self) -> bool {
        self.page != Page::Closed
    }
    pub fn remaining(&self, now: u64) -> u64 {
        self.expires.saturating_sub(now).div_ceil(1000)
    }
    pub fn pending(&self) -> bool {
        self.expires != 0
    }

    fn devices(&mut self, status: &'static str) {
        self.page = Page::Devices;
        self.peer = Peer::None;
        self.expires = 0;
        self.status = status;
    }
    pub fn start(&mut self) {
        self.devices(PROMPT);
    }
    fn close(&mut self) {
        self.start();
        self.page = Page::Closed;
    }
    pub fn toggle(&mut self, peer: Peer) {
        let link = &mut self.bonds[peer as usize];
        *link = match *link {
            Missing => Missing,
            Saved => Offline,
            Offline => Saved,
        };
    }
    pub fn expire(&mut self, now: u64) -> bool {
        if !self.pending() || now < self.expires {
            return false;
        }
        self.devices("Pairing timed out");
        true
    }
    pub fn request(&mut self, same: bool) {
        if self.page == Page::Discover {
            self.page = Page::Compare;
            self.matches = same;
            self.status = "Compare both codes";
        }
    }
    pub fn comparison(&self) -> &'static str {
        if self.page != Page::Compare {
            ""
        } else if self.matches {
            "481 260"
        } else {
            "482 160"
        }
    }
    pub fn test_clicker(&mut self, usage: u16) {
        if !matches!(usage, PLAY_PAUSE | NEXT | PREVIOUS) {
            self.status = "Try a media key";
            return;
        }
        self.physical = usage;
        if self.linked(Clicker) {
            self.page = Page::Details;
            self.expires = 0;
            self.status = "Button changed";
        } else {
            self.bonds[Clicker as usize] = Saved;
            self.devices("Clicker linked");
        }
    }

    pub fn choose(&mut self, key: Key, now: u64) {
        use Page::*;
        let peer = self.peer;
        if key == Key::CloseMenu {
            self.close();
            return;
        }
        if self.page == Details && peer == Clicker && self.linked(peer) && key == Key::Row4 {
            self.page = Test;
            self.expires = now.saturating_add(WINDOW);
            self.status = "Test one button";
            return;
        }
        if matches!(key, Key::Back | Key::Row4) {
            match self.page {
                Devices => self.close(),
                Test if self.linked(peer) => {
                    self.page = Details;
                    self.expires = 0;
                    self.status = "Button unchanged";
                }
                Forget => self.page = Details,
                _ => self.devices(if self.pending() {
                    "Pairing canceled"
                } else {
                    PROMPT
                }),
            }
            return;
        }
        let slot = peer as usize;
        match (self.page, key) {
            (Devices, _) => {
                self.peer = match key {
                    Key::Row1 => Phone,
                    Key::Row2 => Shield,
                    Key::Row3 => Clicker,
                    _ => return,
                };
                if self.bond(self.peer) != Missing {
                    self.page = Details;
                    self.status = "Manage link";
                } else {
                    self.expires = now.saturating_add(WINDOW);
                    (self.page, self.status) = if self.peer == Clicker {
                        (Scan, "Scanning nearby")
                    } else {
                        (Discover, "Visible as Media Puck")
                    };
                }
            }
            (Scan, Key::Row2) => {
                self.page = Test;
                self.status = "Test one button";
            }
            (Compare, Key::Row3) => {
                if self.matches {
                    self.bonds[slot] = Saved;
                    self.devices(if peer == Phone {
                        "Phone paired"
                    } else {
                        "Shield paired"
                    });
                } else {
                    self.devices("Code mismatch");
                }
            }
            (Details, Key::Row1) => self.toggle(peer),
            (Details, Key::Row2) if peer == Clicker => {
                self.action = match self.action {
                    PLAY_PAUSE => NEXT,
                    NEXT => PREVIOUS,
                    _ => PLAY_PAUSE,
                };
            }
            (Details, Key::Row3) => self.page = Forget,
            (Forget, Key::Row3) => {
                self.bonds[slot] = Missing;
                if peer == Clicker {
                    self.physical = UP;
                    self.action = PLAY_PAUSE;
                }
                self.devices("Device forgotten");
            }
            _ => {}
        }
    }
}
