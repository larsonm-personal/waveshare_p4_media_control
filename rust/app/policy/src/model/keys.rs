//! Semantic dial actions. Slot membership, player commands and document
//! names are independent of the declaration order of this enum.
use super::Face;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    #[default]
    None,
    Home,
    Scenes,
    Settings,
    Off,
    Scene1,
    Scene2,
    Scene3,
    Scene4,
    Mute,
    Quieter,
    Louder,
    Motion,
    Power,
    Wake,
    ScrollUp,
    ScrollDown,
    ScreenTimeout,
    SleepTimeout,
    TimeDisplay,
    VolumeTicks,
    AudioInfo,
    VideoInfo,
    Remotes,
    Back,
    Row1,
    Row2,
    Row3,
    Row4,
    Row5,
    SaveDisplay,
    ConnectRemote,
    UseRemote,
    ControlShield,
    ScreenOff,
    NavUp,
    NavDown,
    NavLeft,
    NavRight,
    NavBack,
    NavHome,
    Select,
    Previous,
    Next,
    Play,
    PlayOnly,
    PauseOnly,
    IrTop,
    IrRight,
    IrBottom,
    IrLeft,
    EquipmentTop,
    EquipmentRight,
    EquipmentBottom,
    EquipmentLeft,
    RestoreDefaults,
    ConfirmDefaults,
    CancelDefaults,
    Switches,
    Shortcuts,
    PlayerKeypad,
    RetryOff,
    ArmStep,
    CancelStep,
    PairEquipment,
    NetworkInfo,
    FullRemote,
    ReceiverHandset,
    TvHandset,
    DiscHandset,
    ShieldHandset,
    HandsetZoom,
    PageBack,
    DisplayRows,
    CloseMenu,
    CancelScene,
    Favorites,
}

pub const HANDSET_KEYS: [Key; 4] = [
    Key::ReceiverHandset,
    Key::TvHandset,
    Key::DiscHandset,
    Key::ShieldHandset,
];
pub const IR_KEYS: [Key; 4] = [Key::IrTop, Key::IrRight, Key::IrBottom, Key::IrLeft];
pub const EQUIPMENT_KEYS: [Key; 4] = [
    Key::EquipmentTop,
    Key::EquipmentRight,
    Key::EquipmentBottom,
    Key::EquipmentLeft,
];
pub const SCENE_KEYS: [Key; 4] = [Key::Scene1, Key::Scene2, Key::Scene3, Key::Scene4];

pub(crate) const ROW_KEYS: [Key; 5] = [Key::Row1, Key::Row2, Key::Row3, Key::Row4, Key::Row5];

const WORDS: &[(&str, Key)] = &[
    ("none", Key::None),
    ("home", Key::Home),
    ("favorites", Key::Favorites),
    ("scenes", Key::Scenes),
    ("settings", Key::Settings),
    ("player keypad", Key::PlayerKeypad),
    ("page.back", Key::PageBack),
    ("player.up", Key::NavUp),
    ("player.down", Key::NavDown),
    ("player.left", Key::NavLeft),
    ("player.right", Key::NavRight),
    ("player.select", Key::Select),
    ("player.home", Key::NavHome),
    ("player.back", Key::NavBack),
    ("play", Key::PlayOnly),
    ("pause", Key::PauseOnly),
    ("play/pause", Key::Play),
    ("previous", Key::Previous),
    ("next", Key::Next),
    ("mute", Key::Mute),
    ("select scene 1", Key::Scene1),
    ("select scene 2", Key::Scene2),
    ("select scene 3", Key::Scene3),
    ("select scene 4", Key::Scene4),
    ("all off", Key::Off),
    ("retry off", Key::RetryOff),
    ("cancel scene", Key::CancelScene),
    ("louder", Key::Louder),
    ("quieter", Key::Quieter),
    ("screen off", Key::ScreenOff),
    ("control shield", Key::ControlShield),
    ("connect remote", Key::ConnectRemote),
    ("use remote", Key::UseRemote),
    ("exit remote", Key::Back),
    ("arm step", Key::ArmStep),
    ("cancel step", Key::CancelStep),
    ("display.rows", Key::DisplayRows),
    ("switches.open", Key::Switches),
    ("shortcuts.open", Key::Shortcuts),
    ("pairing.open", Key::PairEquipment),
    ("network.open", Key::NetworkInfo),
    ("full remote", Key::FullRemote),
    ("handset.zoom", Key::HandsetZoom),
    ("ir.open", Key::Remotes),
    ("display.save", Key::SaveDisplay),
    ("defaults.review", Key::RestoreDefaults),
    ("screen timeout", Key::ScreenTimeout),
    ("deep sleep", Key::SleepTimeout),
    ("playback time", Key::TimeDisplay),
    ("volume ring", Key::VolumeTicks),
    ("audio format", Key::AudioInfo),
    ("video format", Key::VideoInfo),
];

impl Key {
    pub fn player_bit(self) -> u32 {
        match self {
            Key::NavUp => 1 << 0,
            Key::NavDown => 1 << 1,
            Key::NavLeft => 1 << 2,
            Key::NavRight => 1 << 3,
            Key::Select => 1 << 4,
            Key::NavBack => 1 << 5,
            Key::NavHome => 1 << 6,
            Key::Play => 1 << 7,
            Key::PlayOnly => 1 << 8,
            Key::PauseOnly => 1 << 9,
            Key::Previous => 1 << 10,
            Key::Next => 1 << 11,
            _ => 0,
        }
    }
    pub fn command_bit(name: &str) -> u32 {
        Self::command_key(name).player_bit()
    }
    pub fn command_key(name: &str) -> Self {
        match name {
            "up" => Self::NavUp,
            "down" => Self::NavDown,
            "left" => Self::NavLeft,
            "right" => Self::NavRight,
            "select" => Self::Select,
            "back" => Self::NavBack,
            "home" => Self::NavHome,
            "toggle" => Self::Play,
            "play" => Self::PlayOnly,
            "pause" => Self::PauseOnly,
            "previous" => Self::Previous,
            "next" => Self::Next,
            _ => Self::None,
        }
    }
    pub fn command(self) -> Option<&'static str> {
        Some(match self {
            Key::NavUp => "up",
            Key::NavDown => "down",
            Key::NavLeft => "left",
            Key::NavRight => "right",
            Key::Select => "select",
            Key::NavBack => "back",
            Key::NavHome => "home",
            Key::Play => "toggle",
            Key::PlayOnly => "play",
            Key::PauseOnly => "pause",
            Key::Previous => "previous",
            Key::Next => "next",
            _ => return None,
        })
    }
    pub fn navigation(self) -> Option<&'static str> {
        self.command()
            .filter(|_| self.player_bit() & crate::routing::ARROWS != 0)
    }
    pub fn usage(code: u32) -> Self {
        match code {
            82 => Self::NavUp,
            81 => Self::NavDown,
            80 => Self::NavLeft,
            79 => Self::NavRight,
            40 => Self::Select,
            41 => Self::NavBack,
            74 => Self::NavHome,
            0x58 => Self::Select,
            _ => Self::None,
        }
    }
    pub fn changes_playback(self, playing: bool) -> bool {
        matches!(self, Self::Play)
            || (self == Self::PlayOnly && !playing)
            || (self == Self::PauseOnly && playing)
    }
    pub fn named(value: &str) -> Option<Self> {
        for &(name, key) in WORDS {
            if name == value {
                return Some(key);
            }
        }
        None
    }
    pub fn name(self) -> Option<&'static str> {
        for &(name, key) in WORDS {
            if key == self {
                return Some(name);
            }
        }
        None
    }

    // Use one assignment test for installed maps, shortcuts and tiles.
    pub(crate) fn panel_key(self, assigned: impl Fn(usize) -> bool) -> Option<bool> {
        if self == Key::FullRemote {
            Some((0..4).any(assigned))
        } else {
            self.handset_slot().map(assigned)
        }
    }

    pub fn handset_slot(self) -> Option<usize> {
        HANDSET_KEYS.iter().position(|&key| key == self)
    }
    pub fn ir_slot(self) -> Option<usize> {
        IR_KEYS.iter().position(|&key| key == self)
    }
    pub fn equipment_slot(self) -> Option<usize> {
        EQUIPMENT_KEYS.iter().position(|&key| key == self)
    }
    pub fn scene_slot(self) -> Option<usize> {
        SCENE_KEYS.iter().position(|&key| key == self)
    }
    pub fn row_slot(self) -> Option<usize> {
        ROW_KEYS.iter().position(|&key| key == self)
    }
}

impl Face {
    /// A home sector and a keyboard shortcut must obey the same permissions.
    pub fn enabled_key(&self, key: Key) -> Key {
        use Key::*;
        let enabled = if let Some(assigned) = key.panel_key(|i| self.handsets[i]) {
            assigned
        } else if let Some(slot) = key.equipment_slot() {
            self.equipment_block[slot].is_none()
        } else if let Some(slot) = key.ir_slot() {
            !self.active_ring().labels[slot].is_empty()
        } else if let Some(slot) = key.scene_slot() {
            !self.scene_tiles[slot].label.is_empty()
        } else {
            match key {
                Mute | Quieter | Louder => self.controls.volume,
                ScreenOff | Home | Favorites | PageBack | Scenes | Settings => true,
                PlayerKeypad => self.controls.navigation,
                NavHome | NavBack => self.controls.navigation && self.player_filter.allows(key),
                PlayOnly | PauseOnly | Play | Previous | Next => {
                    self.controls.playback && self.player_filter.allows(key)
                }
                _ => false,
            }
        };
        if enabled { key } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routing;
    #[test]
    fn action_names_are_unique_in_both_directions() {
        for &(word, key) in WORDS {
            assert_eq!(Key::named(word), Some(key));
            assert_eq!(key.name(), Some(word));
        }
        assert_eq!(Key::named("not a key"), None);
        assert_eq!(Key::Wake.name(), None);
    }

    #[test]
    fn command_masks_do_not_block_local_controls() {
        use super::super::PlayerFilter;
        for allowed in 0..=routing::ALL {
            let filter = PlayerFilter::from_allowed(allowed);
            assert!(filter.allows(Key::Settings));
            for &(_, key) in WORDS {
                let bit = key.player_bit();
                assert_eq!(filter.allows(key), bit == 0 || allowed & bit != 0);
            }
        }
    }

    #[test]
    fn every_player_grant_has_one_command() {
        let mut mask = 0;
        for &(_, key) in WORDS {
            let Some(command) = key.command() else {
                assert_eq!(key.player_bit(), 0);
                continue;
            };
            assert_eq!(Key::command_key(command), key);
            let bit = key.player_bit();
            assert!(bit.is_power_of_two());
            assert_eq!(mask & bit, 0);
            mask |= bit;
        }
        assert_eq!(mask, routing::ALL);
    }
}
