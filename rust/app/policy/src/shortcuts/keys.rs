//! Shortcut keys have a single Ctrl or Alt modifier, with optional Shift.
//! The saved names correspond to contiguous USB keyboard usage IDs.
const FIRST: u8 = 4;

pub const KEY_GROUPS: &[(&str, u8, u8)] = &[
    ("Numbers", 30, 39),
    ("Letters", 4, 29),
    ("Space and symbols", 40, 57),
    ("Function keys", 58, 69),
    ("Navigation", 70, 82),
    ("Number pad", 83, 99),
    ("Other keys", 100, 101),
];
pub const USAGES: [&str; 98] = [
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "g",
    "h",
    "i",
    "j",
    "k",
    "l",
    "m",
    "n",
    "o",
    "p",
    "q",
    "r",
    "s",
    "t",
    "u",
    "v",
    "w",
    "x",
    "y",
    "z",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "0",
    "enter",
    "escape",
    "backspace",
    "tab",
    "space",
    "minus",
    "equal",
    "left_bracket",
    "right_bracket",
    "backslash",
    "non_us_hash",
    "semicolon",
    "quote",
    "backquote",
    "comma",
    "period",
    "slash",
    "caps_lock",
    "f1",
    "f2",
    "f3",
    "f4",
    "f5",
    "f6",
    "f7",
    "f8",
    "f9",
    "f10",
    "f11",
    "f12",
    "print_screen",
    "scroll_lock",
    "pause",
    "insert",
    "home",
    "page_up",
    "delete",
    "end",
    "page_down",
    "right",
    "left",
    "down",
    "up",
    "num_lock",
    "pad_divide",
    "pad_multiply",
    "pad_minus",
    "pad_plus",
    "pad_enter",
    "pad_1",
    "pad_2",
    "pad_3",
    "pad_4",
    "pad_5",
    "pad_6",
    "pad_7",
    "pad_8",
    "pad_9",
    "pad_0",
    "pad_decimal",
    "non_us_backslash",
    "menu",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifiers {
    Ctrl,
    Alt,
    CtrlShift,
    AltShift,
}

impl Modifiers {
    pub const ALL: [Self; 4] = [Self::Ctrl, Self::Alt, Self::CtrlShift, Self::AltShift];

    pub fn from_keys(ctrl: bool, shift: bool) -> Self {
        match (ctrl, shift) {
            (true, false) => Self::Ctrl,
            (true, true) => Self::CtrlShift,
            (false, false) => Self::Alt,
            (false, true) => Self::AltShift,
        }
    }

    pub fn ctrl(self) -> bool {
        matches!(self, Self::Ctrl | Self::CtrlShift)
    }
    pub fn shift(self) -> bool {
        matches!(self, Self::CtrlShift | Self::AltShift)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ctrl => "Ctrl",
            Self::Alt => "Alt",
            Self::CtrlShift => "Ctrl + Shift",
            Self::AltShift => "Alt + Shift",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trigger {
    usage: u8,
    pub modifiers: Modifiers,
}

impl Trigger {
    pub fn new(usage: u8, modifiers: Modifiers) -> Option<Self> {
        key_name(usage)?;
        Some(Self { usage, modifiers })
    }

    pub fn named(name: &str, modifiers: Modifiers) -> Option<Self> {
        let index = USAGES
            .iter()
            .position(|word| word.eq_ignore_ascii_case(name))?;
        Self::new(FIRST + index as u8, modifiers)
    }

    pub fn name(self) -> &'static str {
        USAGES[usize::from(self.usage - FIRST)]
    }
}

pub fn key_name(usage: u8) -> Option<&'static str> {
    USAGES.get(usize::from(usage.checked_sub(FIRST)?)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_usage_has_one_menu_group_and_round_trips_with_all_modifiers() {
        for raw in u8::MIN..=u8::MAX {
            let groups = KEY_GROUPS
                .iter()
                .filter(|&&(_, first, last)| (first..=last).contains(&raw))
                .count();
            assert_eq!(groups, usize::from((4..=101).contains(&raw)));
            for modifiers in Modifiers::ALL {
                let trigger = Trigger::new(raw, modifiers);
                assert_eq!(trigger.is_some(), groups == 1);
                if let Some(trigger) = trigger {
                    assert_eq!(Trigger::named(trigger.name(), modifiers), Some(trigger));
                    assert_eq!(
                        Modifiers::from_keys(modifiers.ctrl(), modifiers.shift()),
                        modifiers
                    );
                }
            }
        }
    }
}
