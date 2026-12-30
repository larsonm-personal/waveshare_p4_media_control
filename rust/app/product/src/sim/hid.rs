//! Bluetooth peers for the display trials. Both input sources pass through
//! the same descriptor decoders used for real reports.
use super::{Dial, KeyboardProbe};
use crate::{
    config::files::factory,
    room::{Phase, Power},
};
use hid_input::{Clicker, NAVIGATION_ID, sample};
use puck_policy::{
    model::{Face, Key, Scene, View},
    rehearsal::hid::{Effect, Event, Facts, Indicators, Labels, Model, Turn},
};
use std::sync::Arc;

pub struct Snapshot {
    pub face: Face,
    pub labels: Labels,
    pub state: Indicators,
}

pub struct Panel {
    pub room: Dial,
    pub keyboard: KeyboardProbe,
    pub face: Face,
    pub state: Indicators,
    pub labels: Labels,
    model: Model,
    clicker: Clicker,
}
impl Panel {
    pub fn new(now: u64) -> Self {
        let mut cfg = factory().model.clone();
        let settings = Arc::make_mut(&mut cfg);
        if let Some(phone) = settings.targets.iter().position(|t| t.id == "phone") {
            settings.initial = phone;
        }
        settings.policy.dark_after = u64::MAX;
        settings.policy.sleep_after = u64::MAX;
        let mut panel = Self {
            room: Dial::new(cfg, now),
            keyboard: KeyboardProbe::default(),
            face: Face::default(),
            state: Indicators::default(),
            labels: Labels::default(),
            model: Model::default(),
            clicker: Clicker::default(),
        };
        panel.sync(now);
        panel.step(Event::Tick, false, now);
        panel.refresh(now);
        panel
    }
    fn facts(&self, now: u64) -> Facts {
        let host = &self.room.run.host;
        let f = &self.room.face;
        let controls = host.controls(now);
        let automatic = host.connected() && host.seen.receiver.at(now) != Power::Unknown;
        Facts {
            automatic,
            connected: host.connected(),
            playback: controls.playback,
            playing: host.playing(now),
            keypad: f.view == View::Keypad,
            route_shield: matches!(f.view, View::Home | View::Keypad)
                && controls.navigation
                && host.routed == Scene::Shield,
            parser: self.clicker.ready(),
            attached: host.player.source,
            active: f.active,
            navigation: automatic && f.controls.navigation,
            follow: f.pages.follow_player,
            warning: automatic && f.warning,
            retry: automatic && host.status().phase == Phase::Failed,
            changed: false,
        }
    }
    fn step(&mut self, event: Event, changed: bool, now: u64) -> Turn {
        let facts = Facts {
            changed,
            ..self.facts(now)
        };
        let turn = self
            .model
            .update(event, facts, now)
            .expect("HID effect queue overflow");
        for effect in turn.effects() {
            self.apply(effect, now);
        }
        turn
    }

    fn apply(&mut self, effect: Effect, now: u64) {
        let room = &mut self.room;
        let log = &mut room.run.host.log;
        match effect {
            Effect::Release(player) => {
                log.line(
                    now,
                    format!("Released key on {} via Bluetooth HID model", player.name()),
                );
            }
            Effect::Media { player, key } => {
                log.media(now, player, key, "Bluetooth HID model");
                room.devices.player.press(player, key, now);
            }
            Effect::Navigation { key, report } => {
                let channel = format!(
                    "Bluetooth HID report {NAVIGATION_ID} link {} byte {}",
                    report.link, report.usage
                );
                if report.usage != media_keys::UP {
                    log.media(now, Scene::Shield, key, &channel);
                } else {
                    log.line(now, format!("Shield neutral via {channel}"));
                }
            }
            Effect::Open => {
                self.clicker.open(sample::CLICKER);
            }
            Effect::Close => self.clicker.close(),
            Effect::Room(key) => room.press(key, now),
            Effect::Highlight(key) => room.face.highlight = key,
            Effect::Receiver => room.devices.reports = !room.devices.reports,
            Effect::Follow(enabled) => room.face.pages_mut().follow_player = enabled,
            Effect::Handheld => room.devices.remote_input(now, log),
            Effect::Lan(connected) => {
                room.run.set_connected(connected, now);
                room.refresh(now);
            }
            Effect::Select(scene) => {
                let name = scene.id();
                if let Some(index) = room.cfg.targets.iter().position(|t| t.id == name) {
                    room.select(index, now);
                }
            }
            Effect::Feed(value) => {
                if let Some(usage) = self.clicker.input(sample::CLICKER_ID, &[value]) {
                    self.step(Event::Report(usage), false, now);
                } else if value != 0 {
                    self.step(Event::Unrecognized, false, now);
                }
            }
        }
    }
    fn sync(&mut self, now: u64) -> bool {
        let changed = self.room.run.host.connected() && self.room.tick(now);
        self.step(Event::Sync, changed, now).changed
    }
    pub fn tick(&mut self, now: u64) -> bool {
        let changed = self.sync(now);
        self.step(Event::Tick, false, now);
        if changed {
            self.refresh(now);
        }
        changed
    }
    pub fn turn(&mut self, steps: i32, now: u64) -> bool {
        if self.model.menu_open() || !self.facts(now).automatic || !self.room.turn(steps, now) {
            return false;
        }
        self.sync(now);
        self.refresh(now);
        true
    }
    pub fn press(&mut self, key: Key, now: u64) {
        if key != Key::None {
            self.send(Event::Press(key), now);
        }
    }
    pub fn simulate(&mut self, event: Event, now: u64) {
        self.send(event, now);
    }
    fn send(&mut self, event: Event, now: u64) {
        if !self.step(Event::Check, false, now).expired {
            self.sync(now);
            self.step(event, false, now);
            self.sync(now);
        }
        self.refresh(now);
    }
    pub fn event(&mut self, line: &str, now: u64) -> bool {
        if let Some(report) = line.strip_prefix("kbd ") {
            match self.keyboard.event(report) {
                Some(0) => {
                    self.step(Event::Release, false, now);
                }
                Some(usage) if !self.model.menu_open() => {
                    self.sync(now);
                    self.refresh(now);
                    let key = self.face.keyboard(usage.into());
                    self.step(Event::Keyboard(key), false, now);
                }
                _ => (),
            }
            self.refresh(now);
            return true;
        }
        let event = match line {
            "match" => Event::PairRequest,
            "wrong" => Event::BadCode,
            "play" => Event::TestPlay,
            "next" => Event::TestNext,
            "prev" => Event::TestPrevious,
            "volume" => Event::TestVolume,
            "tap" => Event::ClickerTap,
            "hold" => Event::HoldKey,
            "clicker" => Event::ClickerLink,
            "player" => Event::PlayerLink,
            "lan" => Event::Lan,
            "receiver" => Event::Receiver,
            "handheld" => Event::Handheld,
            "keypad" => Event::Keypad,
            "follow" => Event::FollowPlayer,
            "ignore" => Event::KeyboardOff,
            _ => return false,
        };
        self.simulate(event, now);
        true
    }
    fn refresh(&mut self, now: u64) {
        let snapshot = self.describe(now);
        self.face = snapshot.face;
        self.labels = snapshot.labels;
        self.state = snapshot.state;
    }
    /// Reading age can change between an update and presenting a frame,
    /// in particular if the window wakes up after a long suspension.
    pub fn describe(&self, now: u64) -> Snapshot {
        let facts = self.facts(now);
        let room = &self.room;
        let mut labels = Labels::default();
        let mut face = if facts.automatic {
            labels.input.clone_from(&room.home.input);
            labels.status.clone_from(&room.home.status);
            labels.note.clone_from(&room.home.note);
            room.face.clone()
        } else {
            Face {
                pages: room.face.pages.clone(),
                ..Default::default()
            }
        };
        let state = self.model.show(facts, now, &mut face, &mut labels);
        Snapshot {
            face,
            labels,
            state,
        }
    }

    pub fn report(&self) -> String {
        let s = &self.state;
        let f = &self.face;
        let l = &self.labels;
        let mut message = if self.room.run.host.connected() {
            "HID online"
        } else {
            "HID offline"
        }
        .to_string();
        for (enabled, flag) in [
            (self.model.menu_open(), "setup"),
            (!self.room.devices.reports, "receiver-off"),
            (s.shield_link, "shield-link"),
            (s.shield_keys, "shield-keys"),
            (s.requesting, "request"),
            (s.testing, "test"),
            (s.held, "held"),
            (s.clicker_saved, "clicker"),
            (s.clicker_on, "clicker-on"),
            (s.player_saved, "player"),
            (s.player_on, "player-on"),
        ] {
            if enabled {
                message.push(' ');
                message.push_str(flag);
            }
        }
        let keyboard = if !f.pages.follow_player {
            "Off"
        } else if !matches!(f.view, View::Home | View::Keypad) {
            "Local menu"
        } else if !f.controls.navigation {
            "No player"
        } else if s.shield_keys {
            "Shield / Bluetooth"
        } else {
            f.active.name()
        };
        format!(
            "{message}|{}|{}|{}|{}|{}|{keyboard}",
            l.peer, l.comparison, l.target, l.status, l.note
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::PageProbe;
    fn tap(panel: &mut Panel, y: i32, now: u64) {
        let key = PageProbe::new(&panel.face).unwrap().at(233, y);
        assert_ne!(key, Key::None, "missing control at {y}");
        panel.press(key, now);
    }
    #[test]
    fn pairing_expires_on_a_static_prompt() {
        let mut p = Panel::new(0);
        tap(&mut p, 143, 1);
        assert!(p.state.requesting);
        assert!(!p.tick(126));
        assert!(p.tick(1001));
        assert_eq!(p.face.menu.rows[3].note, "59 s left");
        assert!(p.tick(60001));
        assert_eq!(p.labels.status, "Pairing timed out");
        p.event("match", 60002);
        assert!(p.labels.comparison.is_empty());
        assert!(!p.state.player_saved);
        tap(&mut p, 143, 60003);
        p.event("match", 60004);
        tap(&mut p, 263, 60005);
        p.event("lan", 60006);
        tap(&mut p, 323, 60007);
        tap(&mut p, 233, 60008);
        tap(&mut p, 233, 60009);
        assert!(!p.face.notice.is_empty());
        assert!(!p.tick(60134));
        assert!(p.tick(61409));
        assert!(p.face.notice.is_empty());
    }
}
