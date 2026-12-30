//! Typed rehearsal inputs and bounded outputs. A key release names the
//! same player as its press. A navigation report includes its own link.
use super::{Key, Peer, Phone, Report, Scene, Shield};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Bluetooth,
    Lan,
    Receiver,
    Handheld,
    FollowPlayer,
    KeyboardOff,
    Keypad,
    Phone,
    Shield,
    PairRequest,
    BadCode,
    ClickerTap,
    HoldKey,
    ClickerLink,
    PlayerLink,
    TestPlay,
    TestNext,
    TestPrevious,
    TestVolume,
    Check,
    Sync,
    Tick,
    Press(Key),
    Keyboard(Key),
    Release,
    Report(u16),
    Unrecognized,
    Show,
}

#[derive(Clone, Copy, Default)]
pub struct Facts {
    pub automatic: bool,
    pub connected: bool,
    pub changed: bool,
    pub playback: bool,
    pub playing: bool,
    pub keypad: bool,
    pub route_shield: bool,
    pub parser: bool,
    pub navigation: bool,
    pub follow: bool,
    pub warning: bool,
    pub retry: bool,
    pub attached: Scene,
    pub active: Scene,
}
impl Facts {
    pub(super) fn player(self) -> Peer {
        match (self.playback, self.attached) {
            (true, Scene::Phone) => Phone,
            (true, Scene::Shield) => Shield,
            _ => Peer::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Media { player: Scene, key: Key },
    Release(Scene),
    Navigation { key: Key, report: Report },
    Open,
    Close,
    Room(Key),
    Highlight(Key),
    Receiver,
    Follow(bool),
    Handheld,
    Lan(bool),
    Select(Scene),
    Feed(u8),
}

#[derive(Default)]
pub struct Turn {
    effects: [Option<Effect>; 4],
    count: usize,
    pub changed: bool,
    pub expired: bool,
}

impl Turn {
    pub fn effects(&self) -> impl Iterator<Item = Effect> + '_ {
        self.effects.iter().flatten().copied()
    }

    pub(super) fn send(&mut self, effect: Effect) {
        if let Some(slot) = self.effects.get_mut(self.count) {
            *slot = Some(effect);
        }
        self.count += 1;
    }

    pub(super) fn overflowed(&self) -> bool {
        self.count > self.effects.len()
    }
}
