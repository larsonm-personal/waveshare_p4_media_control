//! Project a coherent receiver, TV, player and playback snapshot for the dial.
mod playing;
mod receiver;
use playing::Media;
pub use playing::Playing;
pub use puck_room::device::{CastMedia, Readings, ShieldReading, TvReading, cast_inactive};

use avr_control::owned::Reading as Receiver;
use puck_config::{Config, SceneTarget};
use puck_dial::model::*;
use puck_policy::routing::{self, Route, Routes};
use puck_room::TvSource;
use std::sync::Arc;

/// Selected output and the two independently primed subscription tokens.
/// A saved but disconnected output still owns its player. Never turn a
/// missing notification channel into permission to send an IP command.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bluetooth {
    pub player: Scene,
    pub media: Option<std::num::NonZeroU16>,
    pub navigation: Option<std::num::NonZeroU16>,
}

impl Bluetooth {
    pub fn owns(self, scene: Scene) -> bool {
        matches!(scene, Scene::Phone | Scene::Shield) && self.player == scene
    }

    pub(super) fn commands(self, allowed: u32) -> u32 {
        let mut mask = 0;
        if self.media.is_some() {
            mask |= Key::Play.player_bit() | Key::Next.player_bit() | Key::Previous.player_bit();
        }
        if self.player == Scene::Shield && self.navigation.is_some() {
            mask |= routing::ARROWS;
        }
        mask & allowed
    }
}

#[derive(Default)]
pub struct Players {
    pub bluetooth: Bluetooth,
    pub(super) stale: bool,
    pub receiver: Option<Arc<Receiver>>,
    pub input: String,
    pub source: TvSource,
    pub expired: bool,
    tv_off: bool,
    awake: bool,
    shield_buttons: bool,
    app: String,
    cast: Option<Media>,
    pub playing: Option<Arc<Playing>>,
    pub ir_ready: bool,
    pub navigation: Route,
    pub issue: &'static str,
}
impl Players {
    pub fn read(&mut self, c: &Config, f: &mut Face, readings: Readings<'_>) {
        self.receive(f, readings.receiver, readings.receiver_stale, c.ceiling);
        self.source = if readings.inputs_expired {
            TvSource::default()
        } else {
            readings.tv.source()
        };
        self.stale = readings.receiver_stale || readings.receiver.is_none();
        self.expired = readings.receiver_expired;
        self.tv_off = readings.tv.on == Some(false);
        self.awake = readings.shield.on == Some(true);
        self.shield_buttons = readings.shield.buttons;
        readings.shield.app.clone_into(&mut self.app);
        self.cast = readings.cast.and_then(Media::new);
        self.ir_ready = readings.ir_ready;
    }
    pub fn update(
        &mut self,
        routes: &Routes,
        f: &mut Face,
        selected: Option<&SceneTarget>,
        changing: bool,
        disc: u32,
        roku: u32,
    ) {
        let keys = |mask| if self.ir_ready { mask } else { 0 };
        let mut n = routes.resolve(routing::Reading {
            input: &self.input,
            port: &self.source.input,
            selected: selected.map(SceneTarget::route),
            changing,
            tv_off: self.tv_off,
            app: self.source.app,
            expired: self.expired,
            awake: self.awake,
            foreground: !self.app.is_empty(),
            disc: keys(disc),
            roku: keys(roku),
        });
        f.active = n.active;
        self.issue = if !n.mismatch {
            ""
        } else if self.expired {
            "Input expired"
        } else {
            self.source.issue()
        };
        let wireless = self.bluetooth.owns(f.active);
        if wireless {
            let allowed = if changing || self.expired || self.stale || self.receiver.is_none() {
                0
            } else if f.active == Scene::Phone {
                // An audio-only scene does not need an awake TV.
                routing::PLAYBACK
            } else if self.source.app {
                0
            } else {
                n.commands
            };
            n.commands = self.bluetooth.commands(allowed);
        } else if f.active == Scene::Shield && !self.shield_buttons {
            // A read-only Remote session can still identify the app for
            // Cast. This capability applies only to Android TV IP keys.
            n.commands = 0;
        }
        f.controls.navigation = if wireless {
            n.commands & routing::ARROWS != 0
        } else {
            n.commands != 0 && f.active.navigation(true, true).is_some()
        };
        f.player_filter = if wireless
            || (f.controls.navigation && matches!(f.active, Scene::Disc | Scene::Roku))
        {
            PlayerFilter::from_allowed(n.commands)
        } else {
            PlayerFilter::default()
        };
        f.controls.playback = n.commands & routing::PLAYBACK != 0;
        self.navigation = n;
        self.present(f, changing);
    }
}
