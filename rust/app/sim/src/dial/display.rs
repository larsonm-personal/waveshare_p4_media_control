//! Tick the simulated equipment and decide whether the panel needs a
//! refresh. A tick compares only values that can change while polling.
use super::{Devices, Dial, Run};
use puck_config::Config;
use puck_dial::model::*;
use puck_room::{self as room, ButtonState, Feedback, Log};

impl Run {
    /// Paint and input use the same evidence and outlet guard. Borrow
    /// the log separately so an unavailable shortcut can record a reason.
    pub(super) fn buttons<'a>(
        &'a mut self,
        config: &'a Config,
        devices: &'a Devices,
        now: u64,
    ) -> (ButtonState<'a>, Feedback<'a>, &'a mut Log) {
        let h = &mut self.host;
        let linked = h.connected() && self.outlets.is_some();
        let state = ButtonState {
            receiver: h.available(now).then_some(&devices.avr),
            switches: config.switches(),
            seen: &h.seen,
            can_switch: linked && !h.pending(),
            can_light: linked,
        };
        (state, Feedback::from_goals(&self.goals, now), &mut h.log)
    }
}

const TEXT_FIELDS: usize = 14;
pub(super) type Labels = [String; TEXT_FIELDS];

fn labels(f: &Face) -> [&str; TEXT_FIELDS] {
    [
        &f.notice,
        &f.source,
        &f.preset,
        &f.detail,
        &f.audio,
        &f.video,
        &f.volume,
        &f.units,
        if f.view == View::Home { f.time() } else { "" },
        f.home_scene.as_deref().unwrap_or(""),
        &f.scene_tiles[0].label,
        &f.scene_tiles[1].label,
        &f.scene_tiles[2].label,
        &f.scene_tiles[3].label,
    ]
}

#[derive(PartialEq)]
struct DisplayState {
    screen: Screen,
    view: View,
    current_choice: Option<usize>,
    active: Scene,
    blocked: [Option<&'static str>; 4],
    controls: Controls,
    can_turn_off: bool,
    can_retry_off: bool,
    pending: bool,
    warning: bool,
    muted: bool,
    home_scene: bool,
    tiles: [(Scene, bool); 4],
    level: i32,
    playback: Option<(bool, Option<u8>)>,
}

impl From<&Face> for DisplayState {
    fn from(f: &Face) -> Self {
        Self {
            screen: f.screen,
            view: f.view,
            current_choice: f.choices.current,
            active: f.active,
            blocked: f.equipment_block,
            controls: f.controls,
            can_turn_off: f.can_turn_off,
            can_retry_off: f.can_retry_off,
            pending: f.scene_pending,
            warning: f.warning,
            muted: f.muted,
            home_scene: f.home_scene.is_some(),
            tiles: f.scene_tiles.each_ref().map(|t| (t.icon, t.selected)),
            level: f.level,
            playback: (f.view == View::Home).then_some((f.playing, f.percentage())),
        }
    }
}

impl Dial {
    fn poll(&mut self, now: u64) {
        let h = &self.run.host;
        let was_off = h.room_off(now);
        let previous = h.routed;
        self.run.tick(&mut self.devices, now);
        let h = &mut self.run.host;
        let f = &mut self.face;
        let controls = h.controls(now);
        if f.view == View::Keypad && (previous != h.routed || !controls.navigation) {
            f.view = View::Home;
        }
        if f.view == View::Home && !was_off && h.following() && h.room_off(now) {
            f.view = View::Scenes;
        }
        if f.view != View::Keypad {
            f.highlight = Key::None;
        }
        let seen = &h.seen;
        let active = h.pending()
            || (h.connected() && self.devices.pending().is_some())
            || seen.receiver.at(now) == room::Power::On
            || seen.tv.at(now) == room::Power::On
            || seen.switches.iter().any(|s| s.at(now) == room::Power::On);
        self.power.update(now, active, &f.settings);
        f.screen = self.power.screen;
        let zone = controls.volume.then_some(&self.devices.avr.zone);
        if let Some(cmd) = self.volume.update(
            zone,
            now >= self.devices.level_due,
            self.power.screen,
            now,
            &mut h.log,
        ) {
            self.devices.set_level(cmd, now, &mut h.log);
        }
        if let Some(id) = &f.home_scene {
            let current = h.home_scene(now);
            let next = if self.cfg.pages.by_scene.contains_key(current) {
                current
            } else {
                ""
            };
            if id != next {
                self.cfg.pages.install(f, next);
                self.ir.dismiss();
            }
        }
    }
    pub fn refresh(&mut self, now: u64) {
        self.poll(now);
        self.describe(now);
    }
    /// Re-evaluate the display from the last reports without polling devices.
    pub fn describe(&mut self, now: u64) {
        let f = &mut self.face;
        if f.view == View::Browser
            && let Some(browser) = &self.browser
        {
            browser.show(f);
        }
        self.home.show(f, &self.run, &self.devices.avr, now);
        let (state, feedback, _) = self.run.buttons(&self.cfg, &self.devices, now);
        self.buttons
            .show(f, state.ring(&self.cfg.pages, now), feedback, false);
        self.ir.show(f, now);
        self.volume.show(f);
    }

    pub fn tick(&mut self, now: u64) -> bool {
        let before = DisplayState::from(&self.face);
        for (out, value) in self.prior.iter_mut().zip(labels(&self.face)) {
            value.clone_into(out);
        }
        self.refresh(now);
        if self.shortcut_editor().tick(now) || before.screen != self.face.screen {
            return true;
        }
        if self.face.screen != Screen::Awake {
            return false;
        }
        before != DisplayState::from(&self.face) || self.prior != labels(&self.face)
    }
}
