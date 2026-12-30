use super::{Face, Key};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    #[default]
    Off,
    Disc,
    Shield,
    Roku,
    Phone,
}
impl Scene {
    pub const ALL: [Self; 5] = [Self::Off, Self::Disc, Self::Shield, Self::Roku, Self::Phone];
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Disc => "Blu-ray",
            Self::Shield => "Shield",
            Self::Roku => "Roku",
            Self::Phone => "Phone",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Disc => "disc",
            Self::Shield => "shield",
            Self::Roku => "roku",
            Self::Phone => "phone",
        }
    }
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.id() == id)
    }
    /// Scene selection calls standby "off", while the playback field
    /// uses "none" when there is no player to control.
    pub fn playback(self) -> &'static str {
        if self == Self::Off { "none" } else { self.id() }
    }
    pub fn from_playback(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|scene| scene.playback() == value)
    }
    pub fn navigation(self, shield: bool, ir: bool) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Shield if shield => Some(("shield", "Android TV Remote")),
            Self::Roku | Self::Disc if ir => Some((self.id(), "IR")),
            _ => None,
        }
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Controls {
    pub volume: bool,
    pub playback: bool,
    pub navigation: bool,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerFilter(u32);
impl PlayerFilter {
    pub fn from_allowed(commands: u32) -> Self {
        Self(crate::routing::ALL & !commands)
    }
    pub fn block(&mut self, key: Key) {
        self.0 |= key.player_bit();
    }
    pub fn allows(self, key: Key) -> bool {
        self.0 & key.player_bit() == 0
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Playback {
    pub position: u64,
    pub duration: u64,
    pub sampled_at: u64,
    pub playing: bool,
}
impl Playback {
    pub fn position_at(self, now: u64) -> u64 {
        let value = self.position.saturating_add(if self.playing {
            now.saturating_sub(self.sampled_at)
        } else {
            0
        });
        if self.duration != 0 {
            value.min(self.duration)
        } else {
            value
        }
    }
    pub fn playing_at(self, now: u64) -> bool {
        self.playing && (self.duration == 0 || self.position_at(now) < self.duration)
    }
    pub fn toggle(&mut self, now: u64) {
        self.position = self.position_at(now);
        self.sampled_at = now;
        if self.duration != 0 && self.position == self.duration {
            self.position = 0;
            self.playing = true;
        } else {
            self.playing = !self.playing;
        }
    }
}

pub fn db_text(db: f64) -> String {
    format!("{db:.1}")
}
impl Face {
    pub fn show_db(&mut self, db: f64) {
        self.db_range(db, 18.0, -80.0);
    }
    pub fn db_range(&mut self, db: f64, max: f64, min: f64) {
        use std::fmt::Write;
        self.volume.clear();
        write!(&mut self.volume, "{db:.1}").expect("write to string");
        "dB".clone_into(&mut self.units);
        self.level = if max > min {
            ((db - min) * 100.0 / (max - min)).clamp(0.0, 100.0) as i32
        } else {
            0
        };
    }
    pub fn show_playback(&mut self, sample: Playback, now: u64) {
        self.playback_known = true;
        let position = sample.position_at(now);
        self.playing = sample.playing_at(now);
        if sample.duration == 0 {
            self.elapsed_seconds = 0;
            self.remaining_seconds = 0;
            self.time.clear();
            self.progress = -1;
            return;
        }
        self.elapsed_seconds = position / 1000;
        self.remaining_seconds = (sample.duration - position).div_ceil(1000);
        self.progress = (100.0 * position as f64 / sample.duration as f64) as i32;
        self.refresh_time();
    }
    pub fn refresh_time(&mut self) {
        if self.progress < 0 {
            return;
        }
        let (sign, seconds) = if self.settings.elapsed {
            ("", self.elapsed_seconds)
        } else {
            ("-", self.remaining_seconds)
        };
        use std::fmt::Write;
        self.time.clear();
        write!(&mut self.time, "{sign}{}:{:02}", seconds / 60, seconds % 60).unwrap();
    }
}
