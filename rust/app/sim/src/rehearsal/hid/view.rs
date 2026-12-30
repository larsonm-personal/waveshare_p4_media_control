//! Apply the simulated link and pairing state to a fresh room view.
//! Static captions borrow the policy labels. The display owns changing text.
mod menu;
use super::{Bond, Clicker, Facts, Model, NEXT, PLAY_PAUSE, PREVIOUS, Page, Peer, Phone, Shield};
use puck_dial::model::{Face, ListWindow, RemoteState, Scene, View};

#[derive(Default)]
pub struct Labels {
    pub peer: &'static str,
    pub comparison: &'static str,
    pub clicker: &'static str,
    pub target: &'static str,
    pub last: String,
    pub input: String,
    pub status: String,
    pub note: String,
}

#[derive(Default)]
pub struct Indicators {
    pub shield_keys: bool,
    pub shield_link: bool,
    pub requesting: bool,
    pub testing: bool,
    pub clicker_saved: bool,
    pub clicker_on: bool,
    pub held: bool,
    pub player_saved: bool,
    pub player_on: bool,
}

fn label(usage: u16) -> &'static str {
    match usage {
        PLAY_PAUSE => "Play / Pause",
        NEXT => "Next",
        PREVIOUS => "Previous",
        _ => "Released",
    }
}

impl Model {
    pub fn menu_open(&self) -> bool {
        self.pairing.open()
    }

    fn remote(&self, face: &mut Face, now: u64, labels: &mut Labels) {
        let shield = self.direct == Shield;
        let phone = self.direct == Phone;
        face.controls.navigation = if shield {
            self.navigation.output().is_some()
        } else {
            !phone && self.pairing.linked(Shield)
        };
        face.controls.playback = phone && !self.keys.down();
        if shield {
            face.remote = RemoteState::Active;
            face.view = View::Keypad;
            face.active = Scene::Shield;
            labels.status = "Direct Shield".into();
            return;
        }

        face.view = View::Remote;
        face.source = Scene::Phone.name().into();
        if phone {
            face.remote = RemoteState::Active;
            labels.status = "Phone remote".into();
            face.detail = "Playback unknown".into();
            if self.keys.down() {
                face.notice = "Release clicker".into();
            } else if self.pressed != 0
                && now.wrapping_sub(self.pressed) < 1400
                && let Some(last) = self.last
            {
                face.notice = format!("{} sent", label(last.usage));
            }
            return;
        }

        labels.status = "Routing paused".into();
        let (state, detail) = if self.linked == Phone {
            (RemoteState::Ready, "Media keys only")
        } else if self.pairing.bond(Phone) != Bond::Missing {
            (RemoteState::Saved, "Saved device")
        } else {
            (RemoteState::Unpaired, "No phone paired")
        };
        face.remote = state;
        face.detail = detail.into();
        if face.controls.navigation {
            face.notice.clone_from(&labels.input);
        }
    }

    fn automatic(
        &self,
        face: &mut Face,
        labels: &mut Labels,
        facts: Facts,
        player: Peer,
        ready: bool,
    ) {
        face.controls.navigation = facts.navigation
            && !(facts.active == Scene::Shield && self.pairing.bond(Shield) == Bond::Offline);
        face.controls.playback = ready && !self.keys.down();
        if ready || facts.active == Scene::Off || facts.warning {
            return;
        }

        let offline = self.pairing.bond(player) == Bond::Offline;
        labels.status = if player == Peer::None {
            "No HID target".into()
        } else {
            let status = if offline { "disconnected" } else { "unpaired" };
            format!("{} {status}", player.name())
        };
        face.notice = if face.controls.navigation && facts.follow {
            format!("Keys to {}", facts.active.name())
        } else if player == Peer::None {
            "No HID target".into()
        } else if offline {
            "Reconnect in Bluetooth".into()
        } else {
            "Pair in Bluetooth".into()
        };
    }

    pub fn show(&self, f: Facts, now: u64, face: &mut Face, labels: &mut Labels) -> Indicators {
        let p = &self.pairing;
        let player = self.link_control(f);
        let target = p.bond(player);
        let input = p.bond(Clicker);
        let ready = (f.automatic || self.direct == Phone)
            && player != Peer::None
            && self.keys.output() == player.media_link();
        let state = Indicators {
            shield_keys: self.navigation.output().is_some()
                && (f.automatic || self.direct == Shield),
            shield_link: player == Shield,
            requesting: p.page == Page::Discover,
            testing: p.page == Page::Test,
            clicker_saved: input != Bond::Missing,
            clicker_on: input == Bond::Saved,
            held: self.keys.down(),
            player_saved: target != Bond::Missing,
            player_on: if player == Shield {
                target == Bond::Saved
            } else {
                self.linked == player && player != Peer::None
            },
        };
        if !f.automatic {
            let input = if f.connected {
                "Denon unavailable"
            } else if now.wrapping_sub(self.disconnected) >= 5000 {
                "Reading expired"
            } else {
                "LAN offline"
            };

            labels.input = input.into();
        }
        labels.peer = p.peer.name();
        labels.comparison = p.comparison();
        labels.clicker = match input {
            Bond::Missing => "Unpaired",
            Bond::Offline => "Offline",
            Bond::Saved if self.keys.down() => "Key held",
            Bond::Saved => label(p.action),
        };
        labels.target = if ready { player.name() } else { "None" };
        labels.last = if let Some(last) = self.last {
            let name = if Some(last.link) == Phone.media_link() {
                "Phone"
            } else {
                "Shield"
            };
            format!("{name}   {}", label(last.usage))
        } else {
            "None".into()
        };

        if p.open() {
            face.view = View::Browser;
            face.menu = self.menu(f.automatic, now);
            face.list = ListWindow::new(face.menu.rows.len());
            face.controls = Default::default();
            face.warning = false;
            labels.status = p.status.into();
            labels.note = if p.page == Page::Compare {
                "Accept or reject on the dial.".into()
            } else {
                "Media keys paused during setup".into()
            };
            return state;
        }
        if !f.warning && !f.retry {
            let press = if self.presses == 1 {
                "press"
            } else {
                "presses"
            };
            let release = if self.releases == 1 {
                "release"
            } else {
                "releases"
            };
            labels.note = format!("{} {press}   /   {} {release}", self.presses, self.releases);
        }
        if f.automatic {
            self.automatic(face, labels, f, player, ready);
        } else {
            self.remote(face, now, labels);
        }
        state
    }
}
