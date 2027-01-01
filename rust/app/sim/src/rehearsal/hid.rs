//! Bluetooth rehearsal on the desktop and display-only boards. One turn
//! consumes current room facts, returns ordered local effects and never
//! calls a device. The input adapter owns the Rust HID report decoder.
use media_keys::{LinkId, NEXT, Navigation, PLAY_PAUSE, PREVIOUS, Report, Router, UP};
use puck_dial::model::{Key, Scene};

mod pair;
mod turn;
pub use turn::{Effect, Event, Facts, Turn};
mod view;
use Peer::{Clicker, Phone, Shield};
use pair::{Bond, Page, Pairing, Peer};
pub use view::{Indicators, Labels};

#[derive(Clone, Copy, Default)]
pub struct Model {
    pairing: Pairing,
    keys: Router,
    navigation: Navigation,
    last_key: Key,
    subscription: Option<LinkId>,
    generation: u16,
    direct: Peer,
    linked: Peer,
    last: Option<Report>,
    pressed: u64,
    disconnected: u64,
    last_tick: u64,
    presses: u32,
    releases: u32,
}

fn button(usage: u16) -> u8 {
    // Characteristic byte for the example descriptor, before parsing.
    match usage {
        PLAY_PAUSE => 4,
        NEXT => 2,
        PREVIOUS => 8,
        _ => 0,
    }
}

fn nav_byte(key: Key) -> u8 {
    match key {
        Key::NavUp => media_keys::ARROW_UP,
        Key::NavDown => media_keys::ARROW_DOWN,
        Key::NavLeft => media_keys::LEFT,
        Key::NavRight => media_keys::RIGHT,
        Key::Select => media_keys::SELECT,
        Key::NavBack => media_keys::BACK,
        Key::NavHome => media_keys::HOME,
        _ => 0,
    }
}

impl Model {
    fn link_control(&self, f: Facts) -> Peer {
        if f.automatic {
            f.player()
        } else if self.direct == Shield
            || (self.direct == Peer::None && self.pairing.bond(Shield) == Bond::Offline)
        {
            Shield
        } else {
            Phone
        }
    }

    fn connect_phone(&mut self) {
        if self.pairing.bond(Phone) == Bond::Offline {
            self.pairing.toggle(Phone);
        }
        if self.pairing.linked(Phone) {
            self.linked = Phone;
        }
    }

    // Discard a release destined for a connection that no longer exists.
    fn deliver(&mut self, report: Option<Report>, now: u64, t: &mut Turn) {
        let Some(report) = report else { return };
        let Some((peer, player)) = Peer::from_media(report.link) else {
            return;
        };
        if !self.pairing.linked(peer) {
            return;
        }
        if report.usage == UP {
            self.releases = self.releases.wrapping_add(1);
            t.send(Effect::Release(player));
            return;
        }
        let key = match report.usage {
            PLAY_PAUSE => Key::Play,
            NEXT => Key::Next,
            PREVIOUS => Key::Previous,
            _ => return,
        };
        self.presses = self.presses.wrapping_add(1);
        self.last = Some(report);
        self.pressed = now;
        t.send(Effect::Media { player, key });
    }

    fn notify(&self, report: Option<Report>, t: &mut Turn) {
        if let Some(report) = report
            && Some(report.link) == self.subscription
        {
            t.send(Effect::Navigation {
                key: self.last_key,
                report,
            });
        }
    }
    fn release(&mut self, t: &mut Turn) {
        let report = self.navigation.release();
        self.notify(report, t);
    }
    fn nav_route(&mut self, online: bool, selected: bool, t: &mut Turn) {
        if !online {
            self.subscription = None;
        } else if self.subscription.is_none() {
            self.generation = self.generation % u16::MAX + 1;
            self.subscription = LinkId::new(self.generation);
            let neutral = self.subscription.map(|link| Report { link, usage: UP });
            self.notify(neutral, t);
        }
        let report = self
            .navigation
            .route(if selected { self.subscription } else { None });
        self.notify(report, t);
    }
    fn sync(&mut self, f: Facts, now: u64, t: &mut Turn) {
        let previous = self.linked;
        if f.automatic {
            self.linked = f.player();
        }
        let countdown = self.pairing.remaining(now) != self.pairing.remaining(self.last_tick);
        let until = self.pressed.saturating_add(1400);
        let clear =
            self.direct == Phone && self.pressed != 0 && self.last_tick < until && now >= until;
        self.last_tick = now;
        let expired = self.pairing.expire(now);
        if !self.pairing.linked(self.linked) {
            self.linked = Peer::None;
        }
        let shield = self.pairing.linked(Shield);
        let resumed = f.automatic && self.direct != Peer::None;
        if resumed {
            // The room can choose the very same player as direct mode.
            // End that hold before routing the next independent press.
            if self.direct == Shield {
                self.release(t);
            } else {
                let release = self.keys.route(None);
                self.deliver(release, now, t);
            }
        }
        if f.automatic
            || self.pairing.open()
            || (self.direct == Phone && self.linked != Phone)
            || (self.direct == Shield && !shield)
        {
            self.direct = Peer::None;
        }

        let input = self.pairing.page == Page::Test || self.pairing.linked(Clicker);
        if input != f.parser {
            t.send(if input { Effect::Open } else { Effect::Close });
            if !input {
                let up = self.keys.keypad(UP);
                self.deliver(up, now, t);
            }
        }
        let enabled = !self.pairing.open() && (f.automatic || self.direct == Phone);
        let report = self.keys.route(if enabled {
            self.linked.media_link()
        } else {
            None
        });
        self.deliver(report, now, t);
        let nav = if f.automatic {
            f.route_shield
        } else {
            self.direct == Shield
        };
        self.nav_route(shield, !self.pairing.open() && nav, t);
        t.changed = resumed
            || expired
            || countdown
            || clear
            || self.linked != previous
            || (f.changed && !self.pairing.open());
    }

    fn press(&mut self, mut key: Key, keyboard: bool, f: Facts, now: u64, t: &mut Turn) {
        if !keyboard {
            if matches!(key, Key::PlayOnly | Key::PauseOnly) {
                if !f.automatic || f.player() == Peer::None || ((key == Key::PlayOnly) == f.playing)
                {
                    return;
                }
                key = Key::Play;
            }
            if self.pairing.open() {
                self.pairing.choose(key, now);
                if f.automatic && !self.pairing.open() && !matches!(key, Key::Back | Key::CloseMenu)
                {
                    t.send(Effect::Room(Key::Home));
                }
                return;
            }
            if key == Key::Settings {
                self.pairing.start();
                return;
            }
        }
        let byte = nav_byte(key);
        if byte != 0 {
            if self.navigation.output().is_some() {
                let report = self.navigation.press(byte, now);
                if report.is_some() {
                    self.last_key = key;
                    self.notify(report, t);
                    if !keyboard {
                        self.release(t);
                    }
                }
                if f.keypad {
                    t.send(Effect::Highlight(key));
                }
            } else if f.automatic
                && (f.active != Scene::Shield || self.pairing.bond(Shield) == Bond::Missing)
            {
                t.send(Effect::Room(key));
            }
            return;
        }
        if keyboard {
            if key != Key::None {
                t.send(Effect::Room(key));
            }
            return;
        }
        match key {
            Key::Play | Key::Next | Key::Previous => {
                let usage = match key {
                    Key::Play => PLAY_PAUSE,
                    Key::Next => NEXT,
                    _ => PREVIOUS,
                };
                if let Some([press, release]) = self.keys.tap(usage) {
                    self.deliver(Some(press), now, t);
                    self.deliver(Some(release), now, t);
                }
            }
            _ if f.automatic => t.send(Effect::Room(key)),
            Key::ControlShield if self.pairing.linked(Shield) => self.direct = Shield,
            Key::ConnectRemote => self.connect_phone(),
            Key::UseRemote if self.linked == Phone => {
                self.direct = Phone;
                self.pressed = 0;
            }
            Key::Back
            | Key::Scenes
            | Key::Home
            | Key::Scene1
            | Key::Scene2
            | Key::Scene3
            | Key::Scene4
            | Key::Off => self.direct = Peer::None,
            _ => {}
        }
    }

    fn receive(&mut self, usage: u16, now: u64, t: &mut Turn) {
        if usage != UP && self.pairing.page == Page::Test {
            self.pairing.test_clicker(usage);
        } else if usage == UP || (!self.pairing.open() && usage == self.pairing.physical) {
            let report = self
                .keys
                .keypad(if usage == UP { UP } else { self.pairing.action });
            self.deliver(report, now, t);
        }
    }

    /// Apply transitions in order. A state change with more outputs than
    /// the consumer could accept must be retried from the previous model.
    pub fn update(&mut self, event: Event, f: Facts, now: u64) -> Option<Turn> {
        let before = *self;
        let mut t = Turn::default();
        match event {
            Event::Check => t.expired = self.pairing.expire(now),
            Event::Sync => self.sync(f, now, &mut t),
            Event::Tick => {
                let report = self.navigation.tick(now);
                self.notify(report, &mut t);
            }
            Event::Press(key) => self.press(key, false, f, now, &mut t),
            Event::Keyboard(key) => self.press(key, true, f, now, &mut t),
            Event::Release => self.release(&mut t),
            Event::Unrecognized => {
                if self.pairing.page == Page::Test {
                    self.pairing.test_clicker(UP);
                }
            }
            Event::Report(usage) => self.receive(usage, now, &mut t),
            Event::FollowPlayer | Event::KeyboardOff => {
                t.send(Effect::Follow(event == Event::FollowPlayer));
                if event == Event::KeyboardOff {
                    self.release(&mut t);
                }
            }
            Event::Handheld => {
                self.release(&mut t);
                self.direct = Peer::None;
                t.send(Effect::Handheld);
            }
            Event::Keypad => {
                if f.automatic && !self.pairing.open() {
                    t.send(Effect::Room(Key::PlayerKeypad));
                }
            }
            Event::Bluetooth => self.pairing.start(),
            Event::PairRequest | Event::BadCode => {
                self.pairing.request(event == Event::PairRequest)
            }
            Event::Receiver => t.send(Effect::Receiver),
            Event::Lan => {
                self.release(&mut t);
                let up = self.keys.route(None);
                self.deliver(up, now, &mut t);
                self.direct = Peer::None;
                if f.connected {
                    self.disconnected = now;
                }
                t.send(Effect::Lan(!f.connected));
            }
            Event::Phone | Event::Shield => {
                self.direct = Peer::None;
                if f.automatic {
                    let player = if event == Event::Phone {
                        Scene::Phone
                    } else {
                        Scene::Shield
                    };
                    t.send(Effect::Select(player));
                }
            }
            Event::ClickerLink => self.pairing.toggle(Clicker),
            Event::PlayerLink => {
                let peer = self.link_control(f);
                if !f.automatic && peer == Phone && self.linked != Phone {
                    self.connect_phone();
                } else {
                    self.pairing.toggle(peer);
                }
            }
            Event::TestPlay | Event::TestNext | Event::TestPrevious | Event::TestVolume => {
                let byte = match event {
                    Event::TestPlay => button(PLAY_PAUSE),
                    Event::TestNext => button(NEXT),
                    Event::TestPrevious => button(PREVIOUS),
                    _ => 1,
                };
                t.send(Effect::Feed(byte));
                t.send(Effect::Feed(0));
            }
            Event::ClickerTap | Event::HoldKey => {
                let byte = if self.keys.down() {
                    0
                } else {
                    button(self.pairing.physical)
                };
                t.send(Effect::Feed(byte));
                if event == Event::ClickerTap {
                    t.send(Effect::Feed(0));
                }
            }
            Event::Show => {}
        }
        if t.overflowed() {
            *self = before;
            return None;
        }
        Some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_requires_a_live_matching_request() {
        let mut m = Model::default();
        let f = Facts::default();
        m.pairing.choose(Key::Row1, 70);
        m.update(Event::BadCode, f, 71).unwrap();
        m.pairing.choose(Key::Row3, 72);
        assert!(!m.pairing.linked(Phone));
        m.pairing.choose(Key::Row1, 80);
        m.update(Event::PairRequest, f, 81).unwrap();
        assert!(!m.update(Event::Check, f, 60_079).unwrap().expired);
        assert!(m.update(Event::Check, f, 60_080).unwrap().expired);
        assert!(!m.pairing.pending());
        assert_eq!(m.pairing.comparison(), "");
        assert!(!m.pairing.linked(Phone));
    }

    #[test]
    fn receiver_recovery_releases_a_direct_hold_even_on_the_same_phone() {
        let mut m = Model::default();
        let online = Facts {
            automatic: true,
            connected: true,
            playback: true,
            parser: true,
            active: Scene::Phone,
            attached: Scene::Phone,
            ..Default::default()
        };
        let missing = Facts {
            automatic: false,
            playback: false,
            ..online
        };
        m.pairing.choose(Key::Row1, 1);
        m.pairing.request(true);
        m.pairing.choose(Key::Row3, 2);
        m.pairing.choose(Key::Row3, 3);
        m.pairing.choose(Key::Row2, 4);
        m.pairing.test_clicker(NEXT);
        m.pairing.choose(Key::Back, 5);
        let mut step = |event, f, now| {
            m.update(event, f, now)
                .unwrap()
                .effects()
                .collect::<Vec<_>>()
        };
        let press = Effect::Media {
            player: Scene::Phone,
            key: Key::Play,
        };
        assert_eq!(step(Event::Sync, online, 6), []);
        assert_eq!(step(Event::Sync, missing, 9000), []);
        assert_eq!(step(Event::Report(NEXT), missing, 9001), []);
        assert_eq!(step(Event::Report(UP), missing, 9002), []);
        assert_eq!(step(Event::Press(Key::UseRemote), missing, 9003), []);
        assert_eq!(step(Event::Sync, missing, 9004), []);
        assert_eq!(step(Event::Report(NEXT), missing, 9005), [press]);
        assert_eq!(
            step(Event::Sync, online, 9006),
            [Effect::Release(Scene::Phone)]
        );
        assert_eq!(step(Event::Report(NEXT), online, 9007), []);
        assert_eq!(step(Event::Report(UP), online, 9008), []);
        assert_eq!(step(Event::Report(NEXT), online, 9009), [press]);
        assert_eq!(
            step(Event::Report(UP), online, 9010),
            [Effect::Release(Scene::Phone)]
        );
    }

    #[test]
    fn held_navigation_cannot_resume_on_a_new_subscription() {
        let mut m = Model::default();
        let f = Facts {
            automatic: true,
            playback: true,
            route_shield: true,
            attached: Scene::Shield,
            active: Scene::Shield,
            ..Default::default()
        };
        m.pairing.choose(Key::Row2, 1);
        m.pairing.request(true);
        m.pairing.choose(Key::Row3, 2);
        m.pairing.choose(Key::Back, 3);
        let first = |turn: Turn| match turn.effects().next().unwrap() {
            Effect::Navigation { report, .. } => report,
            other => panic!("expected a navigation report, got {other:?}"),
        };
        let ready = first(m.update(Event::Sync, f, 4).unwrap());
        assert_eq!(ready.usage, UP);
        let down = first(m.update(Event::Keyboard(Key::NavRight), f, 5).unwrap());
        assert_eq!(down.link, ready.link);
        assert_eq!(down.usage, u16::from(media_keys::RIGHT));
        m.update(Event::PlayerLink, f, 6).unwrap();
        assert_eq!(m.update(Event::Sync, f, 7).unwrap().effects().count(), 0);
        m.update(Event::PlayerLink, f, 8).unwrap();
        let new = first(m.update(Event::Sync, f, 9).unwrap());
        assert_ne!(new.link, ready.link);
        assert_eq!(new.usage, UP);
        assert_eq!(m.update(Event::Tick, f, 900).unwrap().effects().count(), 0);
        assert_eq!(
            m.update(Event::Release, f, 901).unwrap().effects().count(),
            0
        );
    }

    #[test]
    fn effects_carry_only_the_data_for_their_action() {
        let model = Model::default();
        let facts = Facts {
            automatic: true,
            ..Default::default()
        };
        let check = |event, expected: &[Effect]| {
            let mut copy = model;
            let turn = copy.update(event, facts, 0).unwrap();
            assert_eq!(turn.effects().collect::<Vec<_>>(), expected);
        };
        check(Event::Phone, &[Effect::Select(Scene::Phone)]);
        check(Event::Shield, &[Effect::Select(Scene::Shield)]);
        check(Event::TestNext, &[Effect::Feed(2), Effect::Feed(0)]);
        check(Event::FollowPlayer, &[Effect::Follow(true)]);
        check(Event::KeyboardOff, &[Effect::Follow(false)]);
        check(Event::Lan, &[Effect::Lan(true)]);
        let mut turn = Turn::default();
        for _ in 0..4 {
            turn.send(Effect::Receiver);
        }
        assert!(!turn.overflowed());
        turn.send(Effect::Close);
        assert!(turn.overflowed());
        assert_eq!(turn.effects().count(), 4);
    }
}
