//! Screen activity, timeout settings and wake handling.
use super::{Key, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Awake,
    Dark,
    Asleep,
}

#[derive(Clone, Debug, PartialEq, Eq, Copy)]
pub struct Settings {
    pub dark_after: u64,
    pub sleep_after: u64,
    pub elapsed: bool,
    pub volume_ring: bool,
    pub show_audio: bool,
    pub show_video: bool,
    pub remote_min_button_px: i32,
    pub theme: Theme,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            dark_after: 60_000,
            sleep_after: 14_400_000,
            elapsed: Default::default(),
            volume_ring: true,
            show_audio: true,
            show_video: true,
            remote_min_button_px: 58,
            theme: Default::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Power {
    pub screen: Screen,
    pub allow_sleep: bool,
    last_input: u64,
    last_activity: u64,
}
impl Default for Power {
    fn default() -> Self {
        Self {
            screen: Screen::Awake,
            allow_sleep: true,
            last_input: 0,
            last_activity: 0,
        }
    }
}
impl Power {
    pub fn dark_deadline(&self, cfg: &Settings) -> Option<u64> {
        (self.screen == Screen::Awake).then(|| self.last_input.saturating_add(cfg.dark_after))
    }
    pub fn update(&mut self, now: u64, active: bool, cfg: &Settings) {
        if self.screen == Screen::Asleep {
            return;
        }
        if active {
            self.last_activity = now;
        }
        if self.allow_sleep && now.saturating_sub(self.last_activity) >= cfg.sleep_after {
            self.screen = Screen::Asleep;
        } else if now.saturating_sub(self.last_input) >= cfg.dark_after {
            self.screen = Screen::Dark;
        }
    }
    pub fn accept(&mut self, now: u64, key: Key, detent: bool) -> bool {
        if self.screen == Screen::Asleep && key != Key::Power {
            return false;
        }
        let lit = self.screen == Screen::Awake;
        self.screen = Screen::Awake;
        self.last_input = now;
        self.last_activity = now;
        detent || lit && !matches!(key, Key::Power | Key::Motion | Key::Wake)
    }
}
