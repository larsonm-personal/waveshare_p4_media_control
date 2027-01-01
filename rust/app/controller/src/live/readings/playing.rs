//! Present the observed player and receiver together. Cast supplies
//! optional media status. It never chooses a target or enables a key.
use super::*;
use crate::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Media {
    state: &'static str,
    live: bool,
    clock: Playback,
    codecs: String,
}

impl Media {
    pub(super) fn new(report: CastMedia<'_>) -> Option<Self> {
        // This is the last actual observation. A receiver poll must not
        // restart or advance a Cast clock.
        let clock = Playback::from_report(
            report.state,
            report.live,
            report.position,
            report.duration,
            0,
        )?;
        let state = match report.state {
            "PLAYING" => "Playing",
            "PAUSED" => "Paused",
            "BUFFERING" => "Buffering",
            _ => return None,
        };
        Some(Self {
            state,
            live: report.live,
            clock,
            codecs: report.codecs.to_owned(),
        })
    }

    fn write(&self, out: &mut Json) {
        out.set("state", self.state);
        out.set("live", self.live);
        if !self.codecs.is_empty() {
            out.set("codecs", self.codecs.as_str());
        }
        if self.clock.duration != 0 {
            out.set("elapsed", self.clock.position / 1000);
            out.set("duration", self.clock.duration.div_ceil(1000));
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playing {
    player: Scene,
    app: String,
    input: String,
    mode: String,
    audio: String,
    video: String,
    media: Option<Media>,
}

impl Playing {
    pub(crate) fn write(&self, keys: u32) -> Json {
        let mut view = json!({"player":self.player.name(),"input":self.input});
        for (name, value) in [
            ("mode", &self.mode),
            ("app", &self.app),
            ("audio", &self.audio),
            ("video", &self.video),
        ] {
            if !value.is_empty() {
                view.set(name, value.as_str());
            }
        }
        if let Some(media) = &self.media {
            media.write(&mut view);
        }
        let keys = [
            Key::Previous,
            Key::Play,
            Key::PlayOnly,
            Key::PauseOnly,
            Key::Next,
        ]
        .into_iter()
        .filter(|k| keys & k.player_bit() != 0)
        .filter_map(Key::command)
        .collect::<Vec<_>>();
        view.set("keys", keys);
        view
    }
}

impl Players {
    pub(super) fn present(&mut self, f: &mut Face, changing: bool) {
        let route = &self.navigation;
        // The AVR can keep reporting its last HDMI input after switching
        // to audio only. Keep the raw diagnostics out of the player view.
        let phone = route.active == Scene::Phone;
        if phone || self.input == avr_control::Input::Bluetooth.label() {
            f.video.clear();
        }
        if !self.input.is_empty() {
            f.source.clone_from(&self.input);
        }
        if !route.cast || self.receiver.is_none() {
            self.cast = None;
        }
        // A report of buffering tells us neither which action the next
        // toggle will perform nor how far the player will advance.
        if let Some(media) = &self.cast {
            f.show_playback(media.clock, media.clock.sampled_at);
            f.playback_known = media.state != "Buffering";
        } else {
            f.playing = false;
            f.progress = None;
            f.playback_known = false;
        }
        self.playing = None;
        let Some(r) = self.receiver.as_ref() else {
            return;
        };
        if changing
            || (self.tv_off && !phone)
            || self.expired
            || route.mismatch
            || route.active == Scene::Off
        {
            return;
        }
        if route.active == Scene::Shield && self.awake {
            route.active.name().clone_into(&mut f.source);
        }
        let app = if route.active == Scene::Shield && self.awake {
            self.app.clone()
        } else {
            String::new()
        };
        self.playing = Some(Arc::new(Playing {
            player: route.active,
            app,
            input: r.zone.input.clone(),
            mode: r.zone.mode.clone(),
            audio: f.audio.clone(),
            video: f.video.clone(),
            media: self.cast.clone(),
        }));
    }

    pub(crate) fn media_label(&self) -> &'static str {
        match self.cast.as_ref().map(|m| (m.state, m.live)) {
            Some(("Buffering", _)) => "Cast buffering",
            Some(("Paused", _)) => "Cast paused",
            Some((_, true)) => "Cast live",
            Some(_) => "Cast playing",
            None => "",
        }
    }
}
