//! A GATT server for one selected, bonded player. A Bluetooth connection,
//! a notification subscription and a key destination have different
//! lifetimes. Never let an old key through a renewed subscription.
use crate::{
    Identity, MEDIA_ID, NAVIGATION_ID,
    media_keys::{LinkId, Report},
    player::{Event, Link, Player},
};

/// Handles assigned by the stack after service registration. The player
/// writes the descriptor. Notifications go to the characteristic value.
#[derive(Clone, Copy)]
pub struct Handles {
    pub value: u16,
    pub descriptor: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connection {
    pub handle: u16,
    generation: LinkId,
}

struct Channel {
    id: u8,
    handles: Handles,
    enabled: bool,
    player: Option<Player>,
}

impl Channel {
    fn new(id: u8, handles: Handles) -> Self {
        Self {
            id,
            handles,
            enabled: false,
            player: None,
        }
    }
    fn ready(&self) -> Option<LinkId> {
        self.player.as_ref()?.ready()
    }
}

pub struct Server {
    peer: Option<Identity>,
    allow_navigation: bool,
    connection: Option<Connection>,
    serial: u16,
    secure: bool,
    congested: bool,
    media: Channel,
    navigation: Option<Channel>,
}

fn fresh(serial: &mut u16) -> Option<LinkId> {
    *serial = serial.checked_add(1)?;
    LinkId::new(*serial)
}

impl Server {
    pub fn new(peer: Identity, media: Handles, navigation: Option<Handles>) -> Option<Self> {
        let mut server = Self::unselected(media, navigation)?;
        server.select(peer);
        Some(server)
    }

    /// Keep this server for the lifetime of the adapter, including through
    /// Forget and re-enrollment. A blank profile cannot open a connection.
    pub fn unselected(media: Handles, navigation: Option<Handles>) -> Option<Self> {
        let mut used = [media.value, media.descriptor, 0, 0];
        let n = if let Some(nav) = navigation {
            used[2] = nav.value;
            used[3] = nav.descriptor;
            4
        } else {
            2
        };
        if used[..n]
            .iter()
            .enumerate()
            .any(|(i, h)| *h == 0 || used[..i].contains(h))
        {
            return None;
        }
        Some(Self {
            peer: None,
            allow_navigation: false,
            connection: None,
            serial: 0,
            secure: false,
            congested: false,
            media: Channel::new(MEDIA_ID, media),
            navigation: navigation.map(|h| Channel::new(NAVIGATION_ID, h)),
        })
    }

    /// Keep the same server across player changes. This preserves token
    /// uniqueness even when two players reconnect on the same handle.
    pub fn select(&mut self, peer: Identity) {
        self.select_media_only(peer);
        self.allow_navigation = true;
    }

    pub fn select_media_only(&mut self, peer: Identity) {
        self.clear();
        self.peer = Some(peer);
    }

    /// Before a deliberate Forget, try to release only keys that are
    /// still down. Never send a second release or retry on another peer.
    pub fn retire(&mut self, link: &mut impl Link) {
        for channel in core::iter::once(&mut self.media).chain(&mut self.navigation) {
            if let Some(player) = &mut channel.player {
                player.release(link);
            }
        }
        self.clear();
    }

    fn clear(&mut self) {
        if let Some(c) = self.connection {
            self.disconnect(c);
        }
        self.peer = None;
        self.allow_navigation = false;
    }

    /// Capture the result on the callback thread, before posting events.
    /// The central link to a keyboard or clicker must not replace a player.
    pub fn connect(&mut self, handle: u16, peripheral: bool) -> Option<Connection> {
        if !peripheral || self.peer.is_none() || self.connection.is_some() {
            return None;
        }
        let connection = Connection {
            handle,
            generation: fresh(&mut self.serial)?,
        };
        self.connection = Some(connection);
        Some(connection)
    }

    pub fn disconnect(&mut self, connection: Connection) {
        if self.connection != Some(connection) {
            return;
        }
        self.connection = None;
        self.secure = false;
        self.congested = false;
        for ch in core::iter::once(&mut self.media).chain(&mut self.navigation) {
            ch.enabled = false;
            ch.player = None;
        }
    }

    /// Call on authentication, identity resolution or loss of encryption.
    /// The adapter still has to verify the current bond and role.
    pub fn security(&mut self, link: &mut impl Link, connection: Connection, encrypted: bool) {
        if self.connection == Some(connection) {
            self.secure = encrypted;
            self.refresh(link, connection);
        }
    }

    pub fn congestion(&mut self, link: &mut impl Link, connection: Connection, blocked: bool) {
        if self.connection == Some(connection) {
            self.congested = blocked;
            self.refresh(link, connection);
        }
    }

    /// Accept an entire unprepared Client Characteristic Configuration
    /// write. HID input reports support notifications, never indications.
    pub fn subscribe(
        &mut self,
        link: &mut impl Link,
        connection: Connection,
        descriptor: u16,
        data: &[u8],
    ) -> bool {
        if self.connection != Some(connection) {
            return false;
        }
        let enabled = match data {
            [1, 0] => true,
            [0, 0] => false,
            _ => return false,
        };
        let Some(ch) = core::iter::once(&mut self.media)
            .chain(&mut self.navigation)
            .find(|c| c.handles.descriptor == descriptor)
        else {
            return false;
        };
        if enabled && ch.id == NAVIGATION_ID && !self.allow_navigation {
            return false;
        }
        ch.enabled = enabled;
        self.refresh(link, connection);
        true
    }

    fn refresh(&mut self, link: &mut impl Link, connection: Connection) {
        let Some(peer) = self.peer else { return };
        let available = self.secure && !self.congested && link.trusted(connection.handle, peer);
        for ch in core::iter::once(&mut self.media).chain(&mut self.navigation) {
            if !available || !ch.enabled {
                ch.player = None;
            } else if ch.ready().is_none() {
                let Some(token) = fresh(&mut self.serial) else {
                    continue;
                };
                let mut player =
                    Player::new(token, connection.handle, ch.handles.value, peer, ch.id);
                player.event(
                    link,
                    Event::Subscribe {
                        handle: connection.handle,
                        attribute: ch.handles.value,
                        enabled: true,
                    },
                );
                ch.player = Some(player);
            }
        }
    }

    pub fn media(&self) -> Option<LinkId> {
        self.media.ready()
    }

    pub fn navigation(&self) -> Option<LinkId> {
        self.navigation.as_ref()?.ready()
    }

    /// A send failure retires that channel until a new readiness event.
    /// Report tokens identify one characteristic as well as one interval.
    pub fn send(&mut self, link: &mut impl Link, report: Report) -> bool {
        let (Some(c), Some(peer)) = (self.connection, self.peer) else {
            return false;
        };
        if !link.trusted(c.handle, peer) {
            self.security(link, c, false);
            return false;
        }
        if let Some(p) = &mut self.media.player
            && p.ready() == Some(report.link)
        {
            return p.media(link, report);
        }
        if let Some(p) = self.navigation.as_mut().and_then(|n| n.player.as_mut())
            && p.ready() == Some(report.link)
        {
            return p.navigation(link, report);
        }
        false
    }
}

#[cfg(test)]
mod tests;
