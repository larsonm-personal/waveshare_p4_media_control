//! Public handset actions shared by authoring, setup and installed profiles.
pub mod catalog;
pub const TAGS: &[&str] = &[
    "app_shortcut",
    "numeric_keypad",
    "color_key",
    "secondary_device",
    "voice",
    "handset_only",
    "multi_zone",
    "preset",
    "broadcast_tv",
    "sound_mode",
    "disc_specific",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Receiver,
    Tv,
    Disc,
    Shield,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Unavailable,
    Key,
    TvInput,
    ReceiverInput,
    ReceiverVolume,
    ReceiverCompression,
    Infrared,
}
fn volume(s: &str) -> bool {
    matches!(s, "volume_up" | "volume_down" | "mute")
}
fn compression(s: &str) -> bool {
    matches!(s, "off" | "low" | "medium" | "high" | "auto")
}
fn input(s: &str) -> bool {
    matches!(
        s,
        "BD" | "MPLAY"
            | "SAT/CBL"
            | "BT"
            | "TV"
            | "NET"
            | "GAME"
            | "AUX1"
            | "AUX2"
            | "CD"
            | "PHONO"
            | "TUNER"
    )
}
fn api_only_key(s: &str) -> bool {
    matches!(s, "captions_toggle" | "tv_cc" | "wheel_up" | "wheel_down")
}
fn api_only_id(s: &str) -> bool {
    matches!(
        s,
        "power"
            | "tv_power"
            | "volume_up"
            | "volume_down"
            | "mute"
            | "tv_louder"
            | "tv_quieter"
            | "quick_1"
            | "quick_2"
            | "quick_3"
            | "quick_4"
    )
}
impl Device {
    pub const ALL: [Self; 4] = [Self::Receiver, Self::Tv, Self::Disc, Self::Shield];
    pub fn from_role(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|device| device.role() == name)
    }
    pub const fn index(self) -> usize {
        self as usize
    }
    pub const fn role(self) -> &'static str {
        match self {
            Self::Receiver => "receiver",
            Self::Tv => "tv",
            Self::Disc => "disc",
            Self::Shield => "shield",
        }
    }
    fn key(self, s: &str) -> bool {
        match self {
            Self::Receiver => matches!(
                s,
                "up" | "down"
                    | "left"
                    | "right"
                    | "select"
                    | "back"
                    | "volume_up"
                    | "volume_down"
                    | "mute"
                    | "info"
                    | "option"
                    | "setup"
                    | "setup_open"
                    | "setup_close"
                    | "page_up"
                    | "page_down"
                    | "previous"
                    | "next"
                    | "toggle"
                    | "movie"
                    | "music"
                    | "game"
                    | "pure"
                    | "hdmi_out"
                    | "usb"
                    | "internet_radio"
            ),
            Self::Tv => matches!(
                s,
                "up" | "down"
                    | "left"
                    | "right"
                    | "select"
                    | "back"
                    | "home"
                    | "volume_up"
                    | "volume_down"
                    | "mute"
                    | "0"
                    | "1"
                    | "2"
                    | "3"
                    | "4"
                    | "5"
                    | "6"
                    | "7"
                    | "8"
                    | "9"
                    | "red"
                    | "green"
                    | "yellow"
                    | "blue"
                    | "guide"
                    | "more"
                    | "channel_up"
                    | "channel_down"
                    | "home_hub"
                    | "input"
                    | "settings"
                    | "netflix"
                    | "prime"
                    | "wheel_up"
                    | "wheel_down"
                    | "tv_cc"
                    | "info"
                    | "exit"
                    | "play"
                    | "pause"
                    | "stop"
                    | "rewind"
                    | "forward"
            ),
            Self::Disc => matches!(
                s,
                "up" | "down"
                    | "left"
                    | "right"
                    | "select"
                    | "back"
                    | "home"
                    | "0"
                    | "1"
                    | "2"
                    | "3"
                    | "4"
                    | "5"
                    | "6"
                    | "7"
                    | "8"
                    | "9"
                    | "red"
                    | "green"
                    | "yellow"
                    | "blue"
                    | "audio"
                    | "cc"
                    | "disc_menu"
                    | "status"
                    | "playback_info"
                    | "internet"
                    | "space"
                    | "cancel"
                    | "rewind"
                    | "play"
                    | "forward"
                    | "previous"
                    | "pause"
                    | "next"
                    | "stop"
                    | "popup_menu"
                    | "hdr"
                    | "top_menu"
                    | "option"
            ),
            Self::Shield => matches!(
                s,
                "up" | "down"
                    | "left"
                    | "right"
                    | "select"
                    | "back"
                    | "home"
                    | "toggle"
                    | "forward"
                    | "rewind"
                    | "play"
                    | "pause"
                    | "previous"
                    | "next"
                    | "app_menu"
                    | "settings"
                    | "captions_toggle"
            ),
        }
    }
}

pub fn tag_bit(name: &str) -> u32 {
    TAGS.iter().position(|s| *s == name).map_or(0, |i| 1 << i)
}
pub fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}
pub fn caption(s: &str) -> bool {
    s.len() <= 160 && !s.trim_matches(' ').is_empty() && !s.bytes().any(|c| c < 32 || c == 127)
}
pub fn selected(
    family: Device,
    role: &str,
    id: &str,
    revision: u32,
    expected: &str,
    wanted: u32,
) -> bool {
    family.role() == role
        && identifier(id)
        && id == expected
        && (1..=65535).contains(&revision)
        && revision == wanted
}
pub fn tv_input(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}
pub fn valid(family: Device, kind: Action, id: &str, label: &str, value: &str) -> bool {
    identifier(id) && caption(label) && valid_action(family, kind, value)
}
pub fn valid_action(family: Device, kind: Action, value: &str) -> bool {
    match kind {
        Action::Unavailable => caption(value),
        Action::Key => family.key(value),
        Action::TvInput => tv_input(value),
        Action::ReceiverInput => input(value),
        Action::ReceiverVolume => volume(value),
        Action::ReceiverCompression => compression(value),
        Action::Infrared => value.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Device::*;
    #[test]
    fn role_revision_and_id_must_all_match() {
        assert!(selected(Disc, "disc", "bd-1", 65535, "bd-1", 65535));
        for (r, s, t) in [
            ("tv", 1, 1),
            ("disc", 0, 0),
            ("disc", 65536, 65536),
            ("disc", 1, 2),
        ] {
            assert!(!selected(Disc, r, "bd-1", s, "bd-1", t));
        }
        assert!(!selected(Disc, "disc", "bd-2", 1, "bd-1", 1));
        for bad in ["", "aa/b", "A", "x ", "a\n"] {
            assert!(!identifier(bad));
        }
    }
    #[test]
    fn binding_families_are_separate() {
        use Action::*;
        for (d, a, good, bad) in [
            (Receiver, Key, "page_down", "home"),
            (Disc, Key, "red", "setup"),
            (Tv, Key, "volume_down", "toggle"),
            (Shield, Key, "toggle", "volume_down"),
            (Tv, TvInput, "HDMI_1", "HDMI 1"),
            (Shield, ReceiverVolume, "mute", "louder"),
            (Disc, ReceiverInput, "SAT/CBL", "sat/cbl"),
            (Tv, ReceiverCompression, "auto", "unknown"),
            (Receiver, Infrared, "", "up"),
            (Tv, Unavailable, "No signal", " "),
        ] {
            assert!(valid(d, a, "b", "Button", good));
            assert!(!valid(d, a, "b", "Button", bad));
            assert!(!valid(d, a, "b", "Bad\n", good));
        }
    }
}
