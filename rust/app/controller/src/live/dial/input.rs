//! Local contacts always run before browser input. A browser tap cannot
//! take over an active finger or revive a contact invalidated by a new map.
use super::*;
use puck_dial::{gestures::UNITS, menu::Outcome};
use puck_panel::Edge;
use puck_panel::Motion;
use puck_panel::Point;
use puck_policy::{dial::browser::Gesture, routing::Pins};

impl Dial {
    pub(super) fn screen(&self) -> dial::Screen {
        dial::Screen {
            page: self.face.view,
            overlay: self.face.overlay.is_some(),
            confirming: self.face.restore == Restore::Confirm,
        }
    }
    pub fn contact(&mut self, edge: Edge, x: i32, y: i32) {
        match edge {
            Edge::Down => self.touching = true,
            Edge::Up | Edge::Lost => self.touching = false,
            Edge::Move => {}
        }
        if edge != Edge::Lost {
            self.local_activity();
        }
        // Consume the whole wake contact, including on a handset overlay.
        // An Up delivered after repaint has no matching Down.
        if self.face.screen == Screen::Awake {
            self.surface.record(edge, x, y);
        }
    }
    pub fn touch_sources(&mut self, pins: Pins) {
        if self.sources == pins {
            return;
        }
        self.sources = pins;
        self.surface.bindings_changed();
        if self.panel.viewing() {
            self.panel.pointer(Edge::Lost, Point::default());
        }
    }
    fn cue_bounds(p: Point) -> Area {
        Area::rect(p.x - 39, p.y - 39, 79, 79)
    }
    fn clear_cue(&mut self) {
        if let Some(c) = self.cue.take() {
            self.damage.push(Self::cue_bounds(c.point));
        }
    }
    pub fn show(&mut self, fonts: Option<&dyn Fonts>) -> std::result::Result<(), Invalid> {
        if let Some(fonts) = fonts {
            let presenter = &mut self.presenter;
            if presenter.record(&self.face, Some(&mut self.surface), fonts)? {
                if self.face.overlay.is_some() {
                    self.panel.damage(&self.face, &mut self.damage);
                } else {
                    self.damage.extend_from_slice(presenter.damage());
                }
            }
        } else {
            self.surface.controls(&self.face)?;
        }
        self.controls_current = true;
        if self
            .cue
            .is_some_and(|p| !self.surface.current(p) || self.face.overlay.is_some())
        {
            self.clear_cue();
        }
        Ok(())
    }
    pub fn turn(&mut self, steps: i32) {
        if steps == 0 {
            return;
        }
        self.local_activity();
        if self.face.screen == Screen::Dark {
            self.display.detents = self.display.detents.saturating_add(steps);
            return;
        }
        self.inactive = None;
        self.controls_current = false;
        if self.face.overlay.is_some() {
            self.panel.turn(steps);
            return;
        }
        let motion = self.surface.turn(steps.clamp(-32767, 32767));
        self.motion(motion);
    }
    pub(super) fn motion(&mut self, motion: Motion) {
        if motion.key != Key::None {
            if self.face.overlay.is_some() {
                self.panel.request(motion.key);
            } else {
                self.press(motion.key);
            }
        }
        if motion.pixels != 0 || motion.rows != 0 {
            self.face.edit(
                &mut self.menu,
                Request::Scroll(motion.pixels - motion.rows * UNITS),
            );
        }
        if motion.steps != 0 {
            self.controls.turn(motion.steps);
        }
    }
    fn drain(&mut self) {
        let mut start = None;
        while let Some(sample) = self.surface.take() {
            if self.panel.viewing() {
                self.panel.pointer(sample.edge, sample.point);
            } else {
                let motion = self.surface.handle(sample);
                self.inactive_contact(sample, motion);
                if matches!(sample.edge, Edge::Down) || motion.pressed == Key::None {
                    self.clear_cue();
                    start = if motion.pressed != Key::None && motion.key == Key::None {
                        Some(sample)
                    } else {
                        None
                    };
                }
                self.motion(motion);
            }
            if matches!(sample.edge, Edge::Up) {
                break;
            }
        }
        if let Some(sample) = start {
            self.cue = Some(sample);
            self.damage.push(Self::cue_bounds(sample.point));
        }
    }
    // The phone and the physical dial share route, page and overlay guards.
    pub(super) fn transport_keys(&self) -> u32 {
        if self.controlling_phone() {
            return self.players.bluetooth.commands(routing::PLAYBACK);
        }
        if self.players.playing.is_none()
            || self.face.overlay.is_some()
            || self.face.restore == Restore::Confirm
            || !matches!(self.face.view, View::Home | View::Favorites | View::Keypad)
        {
            return 0;
        }
        self.players.navigation.commands & routing::PLAYBACK
    }

    pub fn press(&mut self, key: Key) {
        self.controls_current = false;
        if self.phone_press(key) {
            return;
        }
        if self.preview.press(&mut self.face, key) {
            self.controls.cancel_level();
            return;
        }
        let nav = &self.players.navigation;
        match self.controls.press(key, self.screen(), nav.commands, |i| {
            self.panel.available[i]
        }) {
            Intent::Pair => self
                .pairing
                .press(&mut self.face, key, &mut self.pending.pair),
            Intent::Panel => self.panel.request(key),
            Intent::Menu => {
                let outcome = self.face.edit(&mut self.menu, Request::Press(key));
                if outcome == Outcome::RestoreDefaults {
                    self.pending.restore = true;
                }
                if outcome.consumed() && self.face.overlay.is_some() {
                    self.panel.close(&mut self.face);
                }
            }
            Intent::HomeScene => {
                self.face.edit(&mut self.menu, Request::Open(View::Home));
            }
            Intent::Player => self.press_player(key),
            Intent::None if key.player_bit() != 0 => self.feedback.blocked("Check player route"),
            _ => {}
        }
    }

    fn press_player(&mut self, key: Key) {
        let nav = &self.players.navigation;
        let Some(name) = key.command() else { return };
        let cmd = PlayerCommand {
            key: name,
            check_tv: nav.check_tv,
        };
        let active = self.face.active;
        if self.players.bluetooth.owns(active) {
            self.player_key = key;
            self.pending.bluetooth = Some(active);
            return;
        }
        let order = if active == Scene::Shield {
            Order::ShieldPlayer(cmd)
        } else if let Some(pad) = self.emitter(active)
            && pad.commands & key.player_bit() != 0
            && let Some(ir) = pad.emit(name)
        {
            if active == Scene::Disc {
                Order::DiscPlayer(cmd, ir)
            } else {
                Order::RokuPlayer(cmd, ir)
            }
        } else {
            self.feedback.blocked("Check player link");
            return;
        };
        self.player_key = key;
        self.pending.action = Some(order);
    }

    pub(super) fn open_page(&mut self, page: View, now: u64) {
        self.face.restore = Restore::Ready;
        self.shortcut_editor().close();
        let f = &mut self.face;
        self.pairing.close(f, &mut self.pending.pair);
        self.preview.close(f);
        f.close_choices();
        let special = matches!(page, View::Pairing | View::Shortcuts);
        f.edit(
            &mut self.menu,
            Request::Open(if special { View::Home } else { page }),
        );
        f.list.set(0);
        if page == View::Pairing {
            self.pairing.open(f);
        }
        if page == View::Shortcuts {
            f.view = View::Settings;
            self.shortcut_editor().press(Key::Shortcuts, now);
        }
    }

    pub(super) fn apply_input(
        &mut self,
        facts: &Facts<'_>,
        reuse: bool,
    ) -> std::result::Result<Option<Compression>, Invalid> {
        let tap = matches!(facts.input, Some(Action::Gesture(Gesture::Tap(_))));
        if tap && self.face.screen == Screen::Dark {
            return Ok(None);
        }
        if self.surface.waiting() || tap {
            if (self.surface.needs_targets() || tap)
                && (!reuse
                    || facts.pairing.is_some()
                    || matches!(facts.input, Some(Action::Guide(_)))
                    || facts.restore_failed
                    || self.face.view == View::Network)
            {
                self.surface.controls(&self.face)?;
            }
            self.drain();
        }
        let mut compression = None;
        match facts.input {
            Some(Action::Follow(enabled)) => {
                self.face.pages_mut().follow_player = enabled;
                self.pending.edit().follow = Some(enabled);
            }
            Some(Action::Playback(key)) => {
                if self.transport_keys() & key.player_bit() == 0 {
                    self.feedback.blocked("Check player route");
                } else {
                    self.press(key);
                }
            }
            Some(Action::Usage(usage)) => {
                let key = self.face.keyboard(usage.into());
                if key != Key::None {
                    self.press(key);
                }
            }
            Some(Action::Handset { role, x, y, .. }) => {
                compression = self.select_key(facts.api, Selection::At { device: role, x, y })
            }
            Some(Action::TvKey(command)) => {
                self.pending.action = Some(Order::TvKey(command.into()))
            }
            Some(Action::ShieldKey(command)) => {
                if facts.api.is_some_and(|keys| keys.shield.contains(&command)) {
                    self.pending.action = Some(Order::ShieldKey(command.into()));
                } else {
                    self.feedback.blocked("Shield key unavailable");
                }
            }
            Some(Action::Gesture(Gesture::Turn(steps))) => self.turn(steps),
            Some(Action::Gesture(Gesture::Tap([x, y, u, v]))) if !self.touching => {
                let start = Point { x, y };
                let end = Point { x: u, y: v };
                if self.panel.viewing() {
                    self.panel.pointer(Edge::Down, start);
                    self.panel.pointer(Edge::Up, end);
                } else {
                    let m = self.surface.browser(start, end);
                    if !m.accepted {
                        self.inactive_tap(start, end);
                    }
                    // Only the local center button can choose a direct phone.
                    if m.key != Key::UseRemote {
                        self.motion(m);
                    }
                }
            }
            _ => {}
        }
        self.panel.process();
        if let Some(press) = self.panel.take(
            facts.role,
            facts.api,
            self.scene.pending() || self.direct.busy(),
        ) {
            compression = self.select_key(facts.api, Selection::Release(press));
        }
        Ok(compression)
    }
}
