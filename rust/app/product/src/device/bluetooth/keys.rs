//! Translate only verified dial commands. A press is never queued for another
//! player. A neutral report may outlive the route, but never its subscription.
use super::player::{Player, Radio};
use hid_input::media_keys::{self as hid, Navigation, Report};
use puck_controller::live::{Bluetooth, Outcome};
use puck_dial::model::{Key, Scene};
use puck_policy::routing::Pins;
use puck_profiles::devices::output::Target;

pub fn media(usage: u16) -> Option<Key> {
    match usage {
        hid::PLAY_PAUSE => Some(Key::Play),
        hid::NEXT => Some(Key::Next),
        hid::PREVIOUS => Some(Key::Previous),
        _ => None,
    }
}

impl Player {
    pub fn bindings(&self) -> Bluetooth {
        let Some(channels) = self.channels() else {
            return Bluetooth::default();
        };
        Bluetooth {
            player: match self.target() {
                Some(Target::Phone) => Scene::Phone,
                Some(Target::Shield) => Scene::Shield,
                None => return Bluetooth::default(),
            },
            media: channels.media,
            navigation: channels.navigation,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Route {
    pub bindings: Bluetooth,
    pub pins: Pins,
    pub scene: u32,
    pub app: Option<u32>,
}

#[derive(Default)]
pub struct Keys {
    held: Option<Route>,
    arrows: Navigation,
}

impl Keys {
    pub fn active(&self) -> bool {
        self.held.is_some()
    }

    pub fn cancel(&mut self, player: &mut Player, radio: &mut impl Radio) -> bool {
        self.held = None;
        self.arrows
            .route(None)
            .is_none_or(|up| player.send(radio, Target::Shield, up))
    }

    pub fn press(
        &mut self,
        player: &mut Player,
        radio: &mut impl Radio,
        route: Route,
        key: Key,
        hold: bool,
        now: u64,
    ) -> Outcome {
        self.cancel(player, radio);
        let output = route.bindings;
        if player.bindings() != output {
            return Outcome::Blocked;
        }
        let Some(target) = player.target() else {
            return Outcome::Blocked;
        };
        if let Some(usage) = [hid::PLAY_PAUSE, hid::NEXT, hid::PREVIOUS]
            .into_iter()
            .find(|&u| media(u) == Some(key))
        {
            let Some(link) = output.media else {
                return Outcome::Blocked;
            };
            return if player.send(radio, target, Report { link, usage })
                && player.send(
                    radio,
                    target,
                    Report {
                        link,
                        usage: hid::UP,
                    },
                ) {
                Outcome::Sent
            } else {
                Outcome::Uncertain
            };
        }
        let button = match key {
            Key::NavLeft => hid::LEFT,
            Key::NavRight => hid::RIGHT,
            Key::NavUp => hid::ARROW_UP,
            Key::NavDown => hid::ARROW_DOWN,
            Key::Select => hid::SELECT,
            Key::NavBack => hid::BACK,
            Key::NavHome => hid::HOME,
            _ => return Outcome::Blocked,
        };
        if target != Target::Shield || output.navigation.is_none() {
            return Outcome::Blocked;
        }
        self.arrows.route(output.navigation);
        let Some(down) = self.arrows.press(button, now) else {
            return Outcome::Blocked;
        };
        if !player.send(radio, target, down) {
            self.arrows = Navigation::default();
            return Outcome::Uncertain;
        }
        if hold {
            self.held = Some(route);
        } else if !self.cancel(player, radio) {
            return Outcome::Uncertain;
        }
        Outcome::Sent
    }

    pub fn tick(
        &mut self,
        player: &mut Player,
        radio: &mut impl Radio,
        route: Option<Route>,
        now: u64,
    ) {
        let Some(original) = self.held else { return };
        if route != Some(original) || player.bindings() != original.bindings {
            self.cancel(player, radio);
        } else if let Some(report) = self.arrows.tick(now)
            && !player.send(radio, Target::Shield, report)
        {
            self.held = None;
            self.arrows = Navigation::default();
        }
    }
}
