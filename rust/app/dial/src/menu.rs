//! Navigation and settings edit state. Edit the visible dial in place.
//! Only history and the two original timer values belong to the session.
use crate::{
    gestures::UNITS,
    model::{Face, Key},
};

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
    ScenePreview,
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
/// Only an explicit confirmation may request a reset. Cancel and ignored
/// keys inside the dialog are consumed so they never reach equipment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ignored,
    Handled,
    RestoreDefaults,
}

impl Outcome {
    pub fn consumed(self) -> bool {
        self != Self::Ignored
    }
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

impl Face {
    pub fn edit(&mut self, session: &mut Session, request: Request) -> Outcome {
        match request {
            Request::Reset => *session = Session::default(),
            Request::Open(next) => session.open(self, next),
            Request::Scroll(amount) => {
                if self.restore != Restore::Confirm {
                    self.list.pixels(amount);
                }
            }
            Request::Press(key) => return session.press(self, key),
        }
        Outcome::Handled
    }

    pub fn turn_list(&mut self, session: &mut Session, steps: i32) {
        let delta = -steps.clamp(-200_000, 200_000) * (UNITS / 3);
        self.edit(session, Request::Scroll(delta));
    }
}

impl Session {
    fn open(&mut self, face: &mut Face, next: Tab) {
        use Tab::*;
        if face.view == Home || next == Home {
            self.used = 0;
        }
        if next == face.view {
            return;
        }
        if next == Settings {
            self.screen_start = 0;
            self.sleep_start = 0;
        }
        if let Some(i) = self.history[..self.used].iter().position(|&v| v == next) {
            self.used = i;
        } else if next != Home
            && matches!(face.view, Favorites | Scenes | Settings | Keypad)
            && self.used < self.history.len()
        {
            self.history[self.used] = face.view;
            self.used += 1;
        }
        face.view = next;
    }

    fn press(&mut self, face: &mut Face, key: Key) -> Outcome {
        use Outcome::{Handled, Ignored, RestoreDefaults};

        if face.restore == Restore::Confirm {
            if matches!(key, Key::ConfirmDefaults | Key::CancelDefaults | Key::Back) {
                face.restore = Restore::Ready;
            }
            return if key == Key::ConfirmDefaults {
                RestoreDefaults
            } else {
                Handled
            };
        }

        match key {
            Key::Home => self.open(face, Tab::Home),
            Key::Scenes => self.open(face, Tab::Scenes),
            Key::Settings => self.open(face, Tab::Settings),
            Key::Favorites => self.open(face, Tab::Favorites),
            Key::PlayerKeypad => {
                if face.controls.navigation {
                    self.open(face, Tab::Keypad);
                }
            }
            Key::PageBack => {
                let mut previous = self.history[..self.used]
                    .last()
                    .copied()
                    .unwrap_or_default();
                if previous == Tab::Keypad && !face.controls.navigation {
                    previous = Tab::Home;
                }
                self.open(face, previous);
            }
            _ if face.view != Tab::Settings => return Ignored,
            Key::RestoreDefaults if face.restore != Restore::Hidden => {
                face.restore = Restore::Confirm
            }
            Key::NetworkInfo if face.network.is_some() => self.open(face, Tab::Network),
            Key::ScrollUp => face.list.scroll(-1),
            Key::ScrollDown => face.list.scroll(1),
            _ => {
                if !self.change_setting(face, key) {
                    return Ignored;
                }
                if face.display_save != Save::Hidden {
                    face.display_save = Save::Ready;
                }
            }
        }
        Handled
    }

    fn change_setting(&mut self, face: &mut Face, key: Key) -> bool {
        let choices = &face.pages.layout.settings;
        let settings = &mut face.settings;
        match key {
            Key::ScreenTimeout => {
                return cycle(
                    &mut settings.dark_after,
                    &mut self.screen_start,
                    &choices.screen_seconds,
                    1_000,
                    0,
                    settings.sleep_after,
                );
            }
            Key::SleepTimeout => {
                return cycle(
                    &mut settings.sleep_after,
                    &mut self.sleep_start,
                    &choices.sleep_minutes,
                    60_000,
                    settings.dark_after,
                    86_400_000,
                );
            }
            Key::TimeDisplay => settings.elapsed = !settings.elapsed,
            Key::VolumeTicks => settings.volume_ring = !settings.volume_ring,
            Key::AudioInfo => settings.show_audio = !settings.show_audio,
            Key::VideoInfo => settings.show_video = !settings.show_video,
            _ => return false,
        }
        true
    }
}

/// A template may have one section whose height is known only at run time
/// (saved shortcuts, installed keys or discovery results). Keep a following
/// fixed entry selectable even when the expanded section is empty.
pub fn entry<T: Copy>(
    actions: &[T],
    block: Option<usize>,
    row: usize,
    items: usize,
) -> Option<(T, usize)> {
    let (slot, index) = match block {
        Some(start) if row >= start && row - start < items => (start, row - start),
        Some(start) if row >= start => (row.checked_sub(items)?.checked_add(1)?, 0),
        _ => (row, 0),
    };
    actions.get(slot).map(|&action| (action, index))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_ends_survive_empty_single_and_long_expansions() {
        let actions = [1, 2, 3];
        for n in [0, 1, 42, 65535] {
            let get = |i| entry(&actions, Some(1), i, n);
            assert_eq!(get(0), Some((1, 0)));
            if n != 0 {
                assert_eq!(get(n), Some((2, n - 1)));
            }
            assert_eq!(get(n + 1), Some((3, 0)));
            assert_eq!(get(n + 2), None);
            assert_eq!(get(usize::MAX), None);
        }
        assert_eq!(entry(&actions, None, 1, 0), Some((2, 0)));
    }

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
