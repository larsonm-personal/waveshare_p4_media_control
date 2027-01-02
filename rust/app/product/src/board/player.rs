//! Local player settings on the private card. The public dial never receives
//! control IDs, credentials or a rendering of this layer.
mod delivery;
use super::*;
use crate::device::bluetooth::{
    keys::Keys,
    pairing::Method,
    player::{Page, Player, Status},
};
use hid::player::{Adapter, MEDIA, NAV};
use puck_profiles::devices::output::Target;

pub(super) struct Panel {
    player: Player,
    radio: Adapter,
    keys: Keys,
    seconds: u64,
}

fn name(target: Target) -> &'static str {
    match target {
        Target::Phone => "Phone",
        Target::Shield => "Shield",
    }
}

impl Panel {
    pub(super) fn load(settings: &Settings) -> Option<Self> {
        if !cfg!(any(feature = "ble-output", feature = "hid-trial")) {
            return None;
        }
        Some(Self {
            player: Player::load(&settings.saved, &Nvs, MEDIA, NAV).ok()?,
            radio: Adapter::default(),
            keys: Keys::default(),
            seconds: 0,
        })
    }

    pub(super) fn active(&self) -> bool {
        !matches!(self.player.page(), Page::Closed)
    }

    pub(super) fn poll_background(&mut self) {
        if !self.active() {
            self.radio.poll(&mut self.player, now());
        }
    }

    fn title(&self) -> &'static str {
        match self.player.page() {
            Page::Closed => "",
            Page::Choose => "Bluetooth player",
            Page::Advertising(..) => "Discoverable",
            Page::Challenge(..) => "Pair this player?",
            Page::Waiting(..) => "Pairing",
            Page::Review(..) => "Save player?",
            Page::Status => match self.player.channels().unwrap().status {
                Status::Selected => "Player selected",
                Status::Disconnected => "Disconnected",
                Status::Blocked => "Output blocked",
                Status::Ready => "Player ready",
            },
            Page::Forget(_) => "Forget player?",
            Page::Failed(_) => "Pairing stopped",
        }
    }
}

impl Room {
    #[cfg(feature = "board-ble")]
    pub(super) fn restore_player(&mut self) {
        if let Some(panel) = &mut self.player
            && let Some(id) = panel.player.identity()
        {
            panel.radio.restore(id);
        }
    }

    #[cfg(any(feature = "ble-output", feature = "hid-trial"))]
    pub(super) fn open_player(&mut self) {
        let Some(panel) = &mut self.player else {
            return;
        };
        panel.player.open(now());
        self.draw_player();
    }

    pub(super) fn player_input(&mut self, pressed: Option<usize>) {
        let Some(panel) = &mut self.player else {
            return;
        };
        let t = now();
        let player = &mut panel.player;
        let page = mem::discriminant(player.page());
        let before = player.channels();
        player.expire(&mut panel.radio, t);
        panel.radio.poll(player, t);
        let changed = page != mem::discriminant(player.page());
        if let Some(button) = pressed
            && (!changed || button == 0)
            && player.tap(button, &mut self.settings.saved, &Nvs, &mut panel.radio, t)
        {
            Media::sync();
        }
        if matches!(player.page(), Page::Closed) {
            self.dismiss_card();
        } else if changed || pressed.is_some() || before != player.channels() {
            self.draw_player();
        } else if panel.seconds != player.seconds(t) {
            panel.seconds = player.seconds(t);
            self.card.countdown(&DisplayLock::take(), panel.seconds);
        }
    }

    fn draw_player(&mut self) {
        let Some(panel) = &self.player else { return };
        let title = panel.title();
        let guard = DisplayLock::take();
        self.begin_card(&guard, title);
        let panel = self.player.as_mut().unwrap();
        let card = &mut self.card;
        panel.seconds = panel.player.seconds(now());
        card.countdown(&guard, panel.seconds);
        match panel.player.page() {
            Page::Closed => {}
            Page::Choose => {
                card.label(&guard, -60, 18, "Make the puck discoverable");
                card.button(&guard, 1, (0, -6), 280, "Phone");
                card.button(&guard, 2, (0, 64), 280, "Shield");
                card.button(&guard, 0, (0, 136), 170, "Cancel");
            }
            Page::Advertising(target, _) => {
                card.label(&guard, -50, 20, &format!("On your {}", name(*target)));
                card.label(&guard, -2, 18, "Open Bluetooth settings");
                card.label(&guard, 42, 18, "Choose Media Puck");
                card.button(&guard, 0, (0, 117), 186, "Cancel");
            }
            Page::Challenge(target, _, _, method) | Page::Waiting(target, _, _, method) => {
                let waiting = matches!(panel.player.page(), Page::Waiting(..));
                card.label(&guard, -62, 20, name(*target));
                if let Some(code) = method.digits() {
                    card.label(&guard, -14, 32, &code);
                } else {
                    card.label(&guard, -14, 20, "No code to compare");
                }
                let hint = match (method, waiting) {
                    (Method::Display(_), false) => "Tap Pair, then enter on player",
                    (Method::Display(_), true) => "Enter the code on the player",
                    (_, true) => "Waiting for the player",
                    (Method::Compare(_), _) => "Do both codes match?",
                    _ => "Pair only your nearby player",
                };
                card.label(&guard, 41, 18, hint);
                if waiting {
                    card.button(&guard, 0, (0, 117), 186, "Cancel");
                } else {
                    card.choice(
                        &guard,
                        if matches!(method, Method::Compare(_)) {
                            "Match"
                        } else {
                            "Pair"
                        },
                    );
                }
            }
            Page::Review(target, ..) => {
                card.label(&guard, -45, 24, name(*target));
                card.label(&guard, 7, 18, "Encrypted and bonded");
                card.label(
                    &guard,
                    49,
                    18,
                    match target {
                        Target::Phone => "Media keys only",
                        Target::Shield => "Media and navigation",
                    },
                );
                card.choice(&guard, "Save");
            }
            Page::Status => {
                let target = panel.player.target().unwrap();
                let channels = panel.player.channels().unwrap();
                card.label(&guard, -65, 20, name(target));
                let label = |ready| if ready { "ready" } else { "unavailable" };
                card.label(
                    &guard,
                    -24,
                    18,
                    &format!("Media {}", label(channels.media.is_some())),
                );
                if target == Target::Shield {
                    card.label(
                        &guard,
                        13,
                        18,
                        &format!("Navigation {}", label(channels.navigation.is_some())),
                    );
                } else {
                    card.label(&guard, 13, 18, "Phone supports media only");
                }
                card.button(&guard, 2, (0, 67), 245, "Forget player");
                card.button(&guard, 0, (0, 136), 170, "Done");
            }
            Page::Forget(_) => {
                card.label(
                    &guard,
                    -36,
                    20,
                    &format!("Remove {}?", name(panel.player.target().unwrap())),
                );
                card.label(&guard, 17, 18, "The input stays saved");
                card.choice(&guard, "Forget");
            }
            Page::Failed(message) => {
                card.label(&guard, -16, 20, message);
                card.button(&guard, 0, (0, 117), 186, "Done");
            }
        }
    }
}
