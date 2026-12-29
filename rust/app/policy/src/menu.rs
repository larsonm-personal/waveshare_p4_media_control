//! Navigation and settings edit state. The owner provides a consistent
//! visible model and its approved timer choices, and persists accepted edits.
use crate::{gestures::UNITS, pages::Key};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Home,
    Favorites,
    Scenes,
    Settings,
    Network,
    Browser,
    Step,
    Playback,
    Remote,
    Keypad,
    Switches,
    Choices,
    Shortcuts,
    Pairing,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restore {
    Hidden,
    Ready,
    Confirm,
    Failed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Save {
    Hidden,
    Ready,
    Saved,
    Failed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model {
    pub view: Tab,
    pub restore: Restore,
    pub save: Save,
    pub position: i32,
    pub rows: u32,
    pub dark: u64,
    pub sleep: u64,
    pub navigation: bool,
    pub network: bool,
    pub elapsed: bool,
    pub volume: bool,
    pub audio: bool,
    pub video: bool,
}
#[derive(Clone, Copy, Debug)]
pub enum Request {
    Reset,
    Press(Key),
    Open(Tab),
    Scroll(i32),
}
#[derive(Default)]
pub struct Session {
    history: [Tab; 4],
    used: usize,
    screen_start: u64,
    sleep_start: u64,
}

fn cycle(
    current: &mut u64,
    start: &mut u64,
    choices: &[i32],
    unit: u64,
    min: u64,
    max: u64,
) -> bool {
    if *start == 0 {
        *start = *current;
    }
    let mut first = None;
    let mut next = None;
    for v in core::iter::once(*start).chain(choices.iter().map(|&n| n.max(0) as u64 * unit)) {
        if v == 0 || v < min || v > max {
            continue;
        }
        first = Some(first.unwrap_or(v).min(v));
        if v > *current {
            next = Some(next.unwrap_or(v).min(v));
        }
    }
    let selected = next.or(first).unwrap_or(*current);
    let changed = selected != *current;
    *current = selected;
    changed
}

impl Model {
    fn scroll(&mut self, delta: i32) {
        if self.restore != Restore::Confirm {
            let limit = self.rows.saturating_sub(4).min(u16::MAX.into()) as i32 * UNITS;
            self.position = self.position.saturating_add(delta).clamp(0, limit);
        }
    }
}

impl Session {
    fn open(&mut self, s: &mut Model, next: Tab) {
        use Tab::*;
        if s.view == Home || next == Home {
            self.used = 0;
        }
        if next == s.view {
            return;
        }
        if next == Settings {
            self.screen_start = 0;
            self.sleep_start = 0;
        }
        if let Some(i) = self.history[..self.used].iter().position(|&v| v == next) {
            self.used = i;
        } else if next != Home
            && matches!(s.view, Favorites | Scenes | Settings | Keypad)
            && self.used < 4
        {
            self.history[self.used] = s.view;
            self.used += 1;
        }
        s.view = next;
    }

    pub fn edit(
        &mut self,
        s: &mut Model,
        request: Request,
        screen: &[i32],
        sleep: &[i32],
    ) -> (bool, bool) {
        let key = match request {
            Request::Reset => {
                *self = Self::default();
                return (true, false);
            }
            Request::Open(next) => {
                self.open(s, next);
                return (true, false);
            }
            Request::Scroll(amount) => {
                s.scroll(amount);
                return (true, false);
            }
            Request::Press(key) => key,
        };
        if s.view == Tab::Settings && key == Key::RestoreDefaults && s.restore != Restore::Hidden {
            s.restore = Restore::Confirm;
            return (true, false);
        }
        if s.restore == Restore::Confirm {
            if matches!(key, Key::ConfirmDefaults | Key::CancelDefaults | Key::Back) {
                s.restore = Restore::Ready;
            }
            return (true, key == Key::ConfirmDefaults);
        }
        match key {
            Key::Home => self.open(s, Tab::Home),
            Key::Scenes => self.open(s, Tab::Scenes),
            Key::Settings => self.open(s, Tab::Settings),
            Key::Favorites => self.open(s, Tab::Favorites),
            Key::NetworkInfo if s.view == Tab::Settings && s.network => self.open(s, Tab::Network),
            Key::PlayerKeypad => {
                if s.navigation {
                    self.open(s, Tab::Keypad)
                }
            }
            Key::PageBack => {
                let previous = self.history[..self.used]
                    .last()
                    .copied()
                    .unwrap_or_default();
                self.open(
                    s,
                    if previous == Tab::Keypad && !s.navigation {
                        Tab::Home
                    } else {
                        previous
                    },
                );
            }
            _ if s.view != Tab::Settings => return (false, false),
            Key::ScrollUp => s.scroll(-UNITS),
            Key::ScrollDown => s.scroll(UNITS),
            _ => {
                match key {
                    Key::ScreenTimeout => {
                        if !cycle(
                            &mut s.dark,
                            &mut self.screen_start,
                            screen,
                            1000,
                            0,
                            s.sleep,
                        ) {
                            return (false, false);
                        }
                    }
                    Key::SleepTimeout => {
                        if !cycle(
                            &mut s.sleep,
                            &mut self.sleep_start,
                            sleep,
                            60000,
                            s.dark,
                            86400000,
                        ) {
                            return (false, false);
                        }
                    }
                    Key::TimeDisplay => s.elapsed = !s.elapsed,
                    Key::VolumeTicks => s.volume = !s.volume,
                    Key::AudioInfo => s.audio = !s.audio,
                    Key::VideoInfo => s.video = !s.video,
                    _ => return (false, false),
                }
                if s.save != Save::Hidden {
                    s.save = Save::Ready;
                }
            }
        }
        (true, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_initial_timer_without_mutating_choices() {
        let mut start = 0;
        let mut n = 75000;
        for expected in [90000, 30000, 75000] {
            assert!(cycle(&mut n, &mut start, &[30, 90, 180], 1000, 0, 120000));
            assert_eq!(n, expected);
        }
        assert!(!cycle(&mut n, &mut start, &[180], 1000, 0, 120000));
    }
}
