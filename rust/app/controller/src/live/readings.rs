//! Project a coherent receiver, TV, player and playback snapshot for the dial.
mod receiver;
pub use puck_room::device::{CastMedia, Readings, ShieldReading, TvReading, cast_inactive};

use avr_control::owned::Reading as Receiver;
use puck_config::{Config, SceneTarget};
use puck_dial::model::*;
use puck_policy::routing::{self, Route, Routes};
use puck_room::TvSource;
use std::sync::Arc;

#[derive(Default)]
pub struct Players {
    pub receiver: Option<Arc<Receiver>>,
    pub input: String,
    pub source: TvSource,
    pub expired: bool,
    tv_off: bool,
    awake: bool,
    foreground: bool,
    cast: Option<Playback>,
    pub ir_ready: bool,
    pub navigation: Route,
    pub issue: &'static str,
}
impl Players {
    pub fn read(&mut self, c: &Config, f: &mut Face, readings: Readings<'_>, now: u64) {
        self.receive(f, readings.receiver, readings.receiver_stale, c.ceiling);
        self.source = if readings.inputs_expired {
            TvSource::default()
        } else {
            readings.tv.source()
        };
        self.expired = readings.receiver_expired;
        self.tv_off = readings.tv.on == Some(false);
        self.awake = readings.shield.on == Some(true);
        self.foreground = readings.shield.foreground;
        self.cast = readings
            .cast
            .and_then(|p| Playback::from_report(p.state, p.live, p.position, p.duration, now));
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
        let n = routes.resolve(routing::Reading {
            input: &self.input,
            port: &self.source.input,
            selected: selected.map(SceneTarget::route),
            changing,
            tv_off: self.tv_off,
            app: self.source.app,
            expired: self.expired,
            awake: self.awake,
            foreground: self.foreground,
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
        f.controls.navigation = n.commands != 0 && f.active.navigation(true, true).is_some();
        f.player_filter = if f.controls.navigation && matches!(f.active, Scene::Disc | Scene::Roku)
        {
            PlayerFilter::from_allowed(n.commands)
        } else {
            PlayerFilter::default()
        };
        f.controls.playback = n.commands & routing::PLAYBACK != 0;
        if !n.cast {
            self.cast = None;
        }
        if let Some(clock) = self.cast {
            f.show_playback(clock, clock.sampled_at);
        } else {
            f.playing = false;
            f.progress = None;
        }
        f.playback_known = false;
        self.navigation = n;
    }
}
