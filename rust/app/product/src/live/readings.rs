//! Project a coherent receiver, TV, player and playback snapshot for the dial.
mod receiver;
pub use receiver::{
    audio_signal, hdmi_signal, public_reading, read_denon, read_signal, signal_fields,
};

use super::tv_source;
use crate::{
    config::{Config, SceneTarget},
    prelude::*,
    room::TvSource,
};
use media_clients::denon::Reading as Receiver;
use puck_policy::{
    model::*,
    routing::{self, Route, Routes},
};
use std::sync::Arc;

pub fn cast_inactive(v: &Json) -> bool {
    v["active_input"] == false || v["hdmi_standby"] == true
}
pub fn playback_clock(media: &Json, now: u64) -> Option<Playback> {
    let playing = match media["state"].text() {
        "PLAYING" => true,
        "PAUSED" | "BUFFERING" => false,
        _ => return None,
    };
    let mut clock = Playback {
        playing,
        sampled_at: now,
        ..Default::default()
    };
    if media["stream_type"] != "LIVE"
        && let (Some(pos), Some(duration)) =
            (media["position_ms"].as_u64(), media["duration_ms"].as_u64())
        && duration > 0
        && pos <= duration
    {
        clock.position = pos;
        clock.duration = duration;
    }
    Some(clock)
}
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
    pub fn read(&mut self, c: &Config, f: &mut Face, v: &Json, now: u64) {
        self.receive(f, &v["denon"], c.ceiling);
        let expired = &v["expired_inputs"];
        self.source = if expired.fields().next().is_none() && expired.entries().is_empty() {
            tv_source(&v["tv"])
        } else {
            TvSource::default()
        };
        self.expired = expired.contains("denon");
        self.tv_off = v["tv"]["on"] == false;
        self.awake = v["shield"]["on"].enabled();
        self.foreground = !v["shield"]["app_id"].text().is_empty();
        let cast = &v["cast"];
        self.cast = if cast_inactive(cast) {
            None
        } else {
            playback_clock(&cast["playback"], now)
        };
        self.ir_ready = v["ir_ready"].enabled();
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
            f.elapsed_seconds = 0;
            f.remaining_seconds = 0;
            f.time.clear();
            f.progress = -1;
        }
        f.playback_known = false;
        self.navigation = n;
    }
}
