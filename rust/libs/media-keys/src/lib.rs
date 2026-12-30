#![no_std]
#![forbid(unsafe_code)]

//! Pure transitions for already decoded HID input. The caller owns each
//! descriptor, trust decision, subscription, monotonic clock and send.
//! Use one instance per input and a nonzero token per output connection.

pub const UP: u16 = 0;
pub const PLAY_PAUSE: u16 = 0xcd;
pub const NEXT: u16 = 0xb5;
pub const PREVIOUS: u16 = 0xb6;

pub fn payload(usage: u16) -> u8 {
    match usage {
        PLAY_PAUSE => 1,
        NEXT => 2,
        PREVIOUS => 4,
        _ => 0,
    }
}

/// A connection token assigned by the caller. Hardware connection handles
/// may be zero or reused and must not serve as tokens.
pub use core::num::NonZeroU16 as LinkId;

/// A report always has a destination. UP releases the key on that link.
/// A transition returning None does not send anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub link: LinkId,
    pub usage: u16,
}

#[derive(Default, Clone, Copy)]
enum Button {
    #[default]
    Idle,
    Sent,
    Suppressed,
}

#[derive(Default, Clone, Copy)]
pub struct Router {
    output: Option<LinkId>,
    button: Button,
}

impl Router {
    pub fn output(&self) -> Option<LinkId> {
        self.output
    }

    pub fn down(&self) -> bool {
        !matches!(self.button, Button::Idle)
    }

    /// Release only the previous player. Wait for the physical button to
    /// come up before allowing another press, even across a disconnect.
    pub fn route(&mut self, next: Option<LinkId>) -> Option<Report> {
        if next == self.output {
            return None;
        }
        let old = core::mem::replace(&mut self.output, next);
        if !matches!(self.button, Button::Sent) {
            return None;
        }
        self.button = Button::Suppressed;
        Some(Report {
            link: old?,
            usage: UP,
        })
    }

    pub fn keypad(&mut self, usage: u16) -> Option<Report> {
        if usage == UP {
            return match core::mem::take(&mut self.button) {
                Button::Sent => Some(Report {
                    link: self.output?,
                    usage: UP,
                }),
                _ => None,
            };
        }
        if self.down() || payload(usage) == 0 {
            return None;
        }
        let Some(link) = self.output else {
            self.button = Button::Suppressed;
            return None;
        };
        self.button = Button::Sent;
        Some(Report { link, usage })
    }

    /// Dispatch both reports in order. A tap never interrupts a hold.
    pub fn tap(&self, usage: u16) -> Option<[Report; 2]> {
        if self.down() || payload(usage) == 0 {
            return None;
        }
        let link = self.output?;
        Some([Report { link, usage }, Report { link, usage: UP }])
    }
}

pub const ARROW_UP: u8 = 1;
pub const ARROW_DOWN: u8 = 2;
pub const LEFT: u8 = 4;
pub const RIGHT: u8 = 8;
pub const SELECT: u8 = 16;
pub const BACK: u8 = 32;
pub const HOME: u8 = 64;

const PULSE: u64 = 55;
const INITIAL: u64 = 500;
const INTERVAL: u64 = 180;

/// Uses single-bit navigation payloads. Only arrows repeat. All times are
/// monotonic milliseconds, with at most one notification per call.
#[derive(Default, Clone, Copy)]
pub struct Navigation {
    output: Option<LinkId>,
    pulse: Pulse,
}

#[derive(Default, Clone, Copy)]
enum Pulse {
    #[default]
    Idle,
    Down {
        key: u8,
        release: u64,
        repeat: u64,
    },
    Waiting {
        key: u8,
        repeat: u64,
    },
}

pub fn navigation_key(key: u8) -> bool {
    matches!(
        key,
        ARROW_UP | ARROW_DOWN | LEFT | RIGHT | SELECT | BACK | HOME
    )
}

impl Navigation {
    pub fn output(&self) -> Option<LinkId> {
        self.output
    }

    pub fn route(&mut self, next: Option<LinkId>) -> Option<Report> {
        if self.output == next {
            return None;
        }
        let old = self.release();
        self.output = next;
        old
    }

    fn begin_pulse(&mut self, key: u8, now: u64, interval: u64) -> Option<Report> {
        let link = self.output?;
        self.pulse = Pulse::Down {
            key,
            release: now.saturating_add(PULSE),
            repeat: now.saturating_add(interval),
        };
        Some(Report {
            link,
            usage: key.into(),
        })
    }

    pub fn press(&mut self, key: u8, now: u64) -> Option<Report> {
        if !matches!(self.pulse, Pulse::Idle) || !navigation_key(key) {
            return None;
        }
        self.begin_pulse(key, now, INITIAL)
    }

    pub fn tick(&mut self, now: u64) -> Option<Report> {
        match self.pulse {
            Pulse::Down {
                key,
                release,
                repeat,
            } if now >= release => {
                // A delayed key-up still leaves an idle gap before another pulse.
                self.pulse = Pulse::Waiting {
                    key,
                    repeat: repeat.max(now.saturating_add(INTERVAL - PULSE)),
                };
                Some(Report {
                    link: self.output?,
                    usage: UP,
                })
            }
            Pulse::Waiting { key, repeat }
                if now >= repeat && matches!(key, ARROW_UP | ARROW_DOWN | LEFT | RIGHT) =>
            {
                self.begin_pulse(key, now, INTERVAL)
            }
            _ => None,
        }
    }

    pub fn release(&mut self) -> Option<Report> {
        match core::mem::take(&mut self.pulse) {
            Pulse::Down { .. } => Some(Report {
                link: self.output?,
                usage: UP,
            }),
            _ => None,
        }
    }
}

/// Suppress repeats and the tail of a chord until the next neutral report.
#[derive(Default, Clone, Copy)]
pub enum Clicker {
    #[default]
    Idle,
    Held,
    Blocked,
}

impl Clicker {
    pub fn change(&mut self, buttons: u8) -> Option<u16> {
        if buttons == 0 {
            return matches!(core::mem::take(self), Self::Held).then_some(UP);
        }
        if !matches!(self, Self::Idle) {
            return None;
        }
        let usage = match buttons {
            1 => PLAY_PAUSE,
            2 => NEXT,
            4 => PREVIOUS,
            _ => {
                *self = Self::Blocked;
                return None;
            }
        };
        *self = Self::Held;
        Some(usage)
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyboardState {
    pub usage: u8,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub gui: bool,
    pub ambiguous: bool,
}

/// Usage i occupies bit i%64 of word i/64. Usage zero is padding.
/// Error usages and a chord of multiple main keys are ambiguous.
pub fn keyboard(mut words: [u64; 4]) -> KeyboardState {
    let modifiers = (words[3] >> 32) as u8;
    let mut state = KeyboardState {
        ctrl: modifiers & 0x11 != 0,
        shift: modifiers & 0x22 != 0,
        alt: modifiers & 0x44 != 0,
        gui: modifiers & 0x88 != 0,
        ..KeyboardState::default()
    };
    words[0] &= !1;
    words[3] &= !(0xff << 32);
    for (index, word) in words.into_iter().enumerate() {
        if word == 0 {
            continue;
        }
        let usage = (index as u32 * 64 + word.trailing_zeros()) as u8;
        if usage <= 3 || state.usage != 0 || !word.is_power_of_two() {
            state.usage = 0;
            state.ambiguous = true;
            break;
        }
        state.usage = usage;
    }
    state
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Press {
    #[default]
    None,
    Plain,
    Shortcut,
}

/// The initial state waits for a completely idle keyboard.
#[derive(Clone, Copy, Default)]
pub struct Matcher {
    armed: bool,
    held: bool,
}

impl Matcher {
    pub fn reset(&mut self) {
        self.armed = false;
    }

    pub fn classify(&mut self, keys: KeyboardState) -> Press {
        if keys.ambiguous {
            self.reset();
            return Press::None;
        }
        if keys.usage == 0 {
            self.held = false;
            if !keys.ctrl && !keys.alt && !keys.shift && !keys.gui {
                self.armed = true;
            }
            return Press::None;
        }
        if !self.armed || self.held {
            return Press::None;
        }
        // Adding a modifier to an already held letter cannot fire a shortcut.
        self.held = true;
        if !keys.ctrl && !keys.alt && !keys.gui && !keys.shift {
            return Press::Plain;
        }
        if !keys.gui && keys.ctrl != keys.alt {
            Press::Shortcut
        } else {
            Press::None
        }
    }
}
