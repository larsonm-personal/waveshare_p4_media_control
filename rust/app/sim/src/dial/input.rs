//! Resolve panel and keyboard input against the last observed room.
//! Each press refreshes the demo once after the action has been accepted.
use super::Dial;
use puck_config::{Button, Equipment};
use puck_dial::{
    menu::{Outcome, Request},
    model::*,
};
use puck_policy::shortcuts::Trigger;
use puck_room::{self as room, LightingResult};

impl Dial {
    pub fn scroll(&mut self, pixels: i32, now: u64) {
        if self.power.accept(now, Key::None, false) {
            self.face.edit(&mut self.menu, Request::Scroll(pixels));
        }
    }
    pub fn turn(&mut self, steps: i32, now: u64) -> bool {
        let waking = self.power.screen == Screen::Dark;
        if steps == 0 || !self.power.accept(now, Key::None, true) {
            return false;
        }
        self.ir.dismiss();
        let f = &mut self.face;
        if f.restore != Restore::Confirm && f.view != View::Network {
            if f.view == View::Browser {
                if let Some(b) = &mut self.browser {
                    b.scroll(steps.saturating_neg());
                }
            } else if f.view == View::Switches {
                self.switches.scroll(f, steps.saturating_neg());
            } else if f.smooth_list() {
                f.turn_list(&mut self.menu, steps);
            } else {
                let enabled = self.run.host.controls(now).volume;
                if waking || enabled {
                    self.volume.turn(steps, waking, now, &mut self.run.host.log);
                }
                if enabled && f.view == View::Scenes {
                    f.view = View::Home;
                }
            }
        }
        self.refresh(now);
        true
    }
    pub fn select(&mut self, index: usize, now: u64) {
        if !self.run.host.connected() {
            return;
        }
        if let Some(t) = self.cfg.targets.get(index) {
            self.run.select(t, now);
            self.face.view = if self.run.host.shutting_down() {
                View::Scenes
            } else {
                View::Home
            };
        }
    }
    pub fn shortcut(&mut self, t: Trigger, now: u64) {
        self.shortcut_editor().tick(now);
        if self.shortcut_editor().capture(t) {
            return;
        }
        let (key, button) = room::shortcut(
            &self.face,
            self.keyboard.find(&self.face, t),
            now,
            &mut self.run.host.log,
        );
        if key != Key::None {
            self.press(key, now);
        } else if let Some(Button::Handset { role, button }) = button {
            self.run
                .host
                .log
                .line(now, format!("{role} / {button} - Remote unavailable"));
        } else if let Some(b) = button.cloned()
            && self.power.accept(now, Key::None, false)
        {
            self.equipment(Key::None, Some(&b), now);
            self.refresh(now);
        }
    }
    fn equipment(&mut self, k: Key, b: Option<&Button>, now: u64) {
        let (state, feedback, log) = self.run.buttons(&self.cfg, &self.devices, now);
        let Some(selection) = self.buttons.resolve(
            &mut self.face,
            state.ring(&self.cfg.pages, now),
            k,
            b,
            feedback,
            log,
        ) else {
            return;
        };
        let has_receiver = state.receiver.is_some();
        let h = &mut self.run.host;
        let goals = &mut self.run.goals;
        match selection.action {
            Equipment::Lighting(target) => {
                goals.lights.press(&target, now, &mut h.log);
                if !self
                    .run
                    .outlets
                    .as_mut()
                    .is_some_and(|p| p.activate(&target))
                {
                    goals
                        .lights
                        .finish(LightingResult::Refused, now, &mut h.log);
                }
            }
            Equipment::Accessory { target, on } => {
                if goals.accessories.press(&target, on, selection.slot, now)
                    && let Some(p) = &mut self.run.outlets
                {
                    p.start_scene();
                }
            }
            Equipment::Compression(level) => {
                if has_receiver {
                    goals
                        .compression
                        .request(level, &self.devices.avr, now, &mut h.log);
                }
            }
            Equipment::Choose => {}
        }
    }
    pub fn press(&mut self, k: Key, now: u64) {
        if self.power.accept(now, k, false) && !self.shortcut_editor().press(k, now) {
            self.action(k, now);
        }
        self.refresh(now);
    }

    fn navigate(&mut self, key: Key, now: u64) {
        let f = &mut self.face;
        let h = &mut self.run.host;
        if !(f.on_ring() || f.view == View::Keypad) || h.navigation(now).is_none() {
            return;
        }
        if f.view == View::Keypad {
            f.highlight = key;
        }
        let channel = if h.routed == Scene::Roku {
            "IR recorder"
        } else {
            "Android TV Remote model"
        };
        h.log.media(now, h.routed, key, channel);
    }

    fn playback(&mut self, key: Key, now: u64) {
        let h = &mut self.run.host;
        if !h.controls(now).playback {
            return;
        }
        if !matches!(key, Key::Next | Key::Previous) && !key.changes_playback(h.playing(now)) {
            return;
        }
        h.log.media(now, h.routed, key, "player model");
        self.devices.player.press(h.routed, key, now);
    }

    fn switch_menu(&mut self, key: Key, now: u64) {
        let f = &mut self.face;
        let Some(target) = self.switches.press(f, key) else {
            return;
        };
        if self.run.host.connected() {
            self.run.select(&target, now);
            self.switches.close(f, View::Home);
        } else if let Some(row) = f.menu.rows.first_mut() {
            row.note = "Reconnect to try".into();
        }
    }

    fn save_display(&mut self, now: u64) {
        let f = &mut self.face;
        if f.view != View::Settings
            || !matches!(f.display_save, DisplaySave::Ready | DisplaySave::Failed)
        {
            return;
        }
        let saved = self
            .options
            .display
            .as_mut()
            .is_some_and(|save| save(&f.settings));
        let (result, message) = if saved {
            (DisplaySave::Saved, "Display settings saved")
        } else {
            (DisplaySave::Failed, "Save display failed")
        };
        f.display_save = result;
        self.run.host.log.line(now, message);
    }

    fn browser_key(&mut self, key: Key) {
        let Some(browser) = &mut self.browser else {
            return;
        };
        let face = &mut self.face;
        match key {
            Key::Back | Key::CloseMenu => {
                face.list_revision = face.list_revision.wrapping_add(1);
                if key == Key::CloseMenu {
                    while browser.back() {}
                } else if browser.back() {
                    return;
                }
                face.list = self.browser_origin;
                face.view = View::Settings;
            }
            Key::ScrollUp => browser.scroll(-1),
            Key::ScrollDown => browser.scroll(1),
            _ if key.row_slot().is_some_and(|i| i < 4) => {
                face.list_revision = face.list_revision.wrapping_add(1);
                if let Some((slot, button)) = browser.open(key) {
                    self.bind(slot, button);
                }
            }
            _ => {}
        }
    }

    fn action(&mut self, k: Key, now: u64) {
        self.ir.dismiss();
        let f = &mut self.face;
        if f.restore == Restore::Confirm {
            if f.edit(&mut self.menu, Request::Press(k)) == Outcome::RestoreDefaults {
                self.restore(now);
            }
            return;
        }
        if k == Key::ConfirmDefaults {
            return;
        }
        if f.view == View::Choices {
            if matches!(k, Key::ScrollUp | Key::ScrollDown) {
                f.list.scroll(if k == Key::ScrollUp { -1 } else { 1 });
            } else {
                self.equipment(k, None, now);
            }
            return;
        }
        if f.view == View::Switches {
            self.switch_menu(k, now);
            return;
        }
        if k.navigation().is_some() {
            self.navigate(k, now);
            return;
        }
        let h = &mut self.run.host;
        if f.view == View::Keypad {
            f.highlight = k;
        }
        if matches!(k, Key::PlayerKeypad | Key::PageBack) {
            f.controls = h.controls(now);
        }
        if f.edit(&mut self.menu, Request::Press(k)).consumed() {
            return;
        }
        if let Some(slot) = k.scene_slot() {
            self.select(slot + 1, now);
            return;
        }
        match k {
            _ if k.equipment_slot().is_some() => self.equipment(k, None, now),
            _ if k.ir_slot().is_some() => self.ir.press(f, &self.cfg.pages, k, now, &mut h.log),
            Key::Switches if f.view == View::Settings && f.has_switches => self.switches.open(f),
            Key::Off => self.select(0, now),
            Key::CancelScene => h.cancel(now),
            Key::RetryOff if f.view == View::Scenes && h.shutting_down() => {
                self.run.retry(now);
            }
            Key::Mute if h.controls(now).volume => self.volume.toggle(now),
            Key::Play | Key::PlayOnly | Key::PauseOnly | Key::Previous | Key::Next => {
                self.playback(k, now)
            }
            Key::SaveDisplay => self.save_display(now),
            Key::Remotes if self.browser.is_some() => {
                self.browser_origin = f.list;
                f.view = View::Browser;
            }
            _ if f.view == View::Browser => self.browser_key(k),
            _ => {}
        }
    }
}
