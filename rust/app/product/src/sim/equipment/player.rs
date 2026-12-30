//! Independent playback clocks for the demo's sources. Only an observed
//! source can accept a key. A power cycle clears every session.
use crate::room::PlayerReport;
use puck_policy::model::{Key, Playback, Scene};

const SONGS: [&str; 3] = ["Night Train", "Blue Hour", "Old Town"];
pub(super) fn sample(source: Scene) -> (&'static str, &'static str, u64) {
    match source {
        Scene::Disc => ("DTS-HD MA", "HEVC  2160p  HDR10", 6730),
        Scene::Shield => ("TrueHD  /  Atmos", "HEVC  2160p  Dolby Vision", 5460),
        Scene::Roku => ("Dolby Digital Plus", "H.264  1080p  SDR", 2580),
        Scene::Phone => ("Stereo", "", 236),
        Scene::Off => ("", "", 0),
    }
}
#[derive(Clone, Default, Debug)]
struct Session {
    clock: Playback,
    track: usize,
}
#[derive(Clone, Default, Debug)]
pub struct Player {
    sessions: [Session; Scene::ALL.len()],
    active: Scene,
    pub fixed: bool,
    ready: u64,
    joining: bool,
}
impl Player {
    pub(super) fn new(fixed: bool) -> Self {
        Self {
            joining: true,
            fixed,
            ..Default::default()
        }
    }

    pub fn remote_input(&mut self, at: u64) {
        self.active = Scene::Off;
        self.joining = true;
        self.ready = at;
    }
    pub fn standby(&mut self) {
        *self = Self {
            fixed: self.fixed,
            ..Default::default()
        };
    }
    pub fn waiting(&self, now: u64) -> bool {
        now < self.ready
    }
    pub fn read(&mut self, source: Scene, now: u64, out: &mut PlayerReport) {
        if source == Scene::Off || self.waiting(now) {
            *out = PlayerReport::default();
            return;
        }
        self.active = source;
        let Session { clock, track } = &mut self.sessions[source as usize];
        let (audio, video, seconds) = sample(source);
        if clock.duration == 0 {
            let duration = seconds * 1000;
            let position = if self.fixed {
                duration * 38 / 100
            } else if self.joining {
                duration * 3 / 8
            } else {
                0
            };
            *clock = Playback {
                position,
                duration,
                sampled_at: now,
                playing: true,
            };
        }
        self.joining = false;
        if self.fixed {
            clock.sampled_at = now;
        }
        out.source = source;
        out.stamp = now;
        out.clock = *clock;
        audio.clone_into(&mut out.audio);
        video.clone_into(&mut out.video);
        let title = if source == Scene::Phone {
            SONGS[*track]
        } else {
            ""
        };
        title.clone_into(&mut out.title);
    }
    pub fn chapter(&self) -> usize {
        self.sessions[self.active as usize].track + 1
    }
    pub fn next_title(&self) -> &'static str {
        SONGS[self.chapter() % SONGS.len()]
    }
    pub fn press(&mut self, source: Scene, key: Key, now: u64) {
        if self.active == Scene::Off || source != self.active {
            return;
        }
        let Session { clock, track } = &mut self.sessions[source as usize];
        if self.fixed {
            clock.sampled_at = now;
        }
        if key.changes_playback(clock.playing_at(now)) {
            clock.toggle(now);
        }
        if !matches!(key, Key::Next | Key::Previous) {
            return;
        }
        let next = key == Key::Next;
        *track = if next {
            (*track + 1) % SONGS.len()
        } else if *track == 0 {
            SONGS.len() - 1
        } else {
            *track - 1
        };
        clock.sampled_at = now;
        clock.position = if self.fixed {
            let percent = (100 * clock.position / clock.duration) as i32;
            clock.duration * (percent + if next { 10 } else { -10 }).clamp(0, 99) as u64 / 100
        } else {
            0
        };
    }
}
