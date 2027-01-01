//! Buttons, their hit regions, and default actions.
use super::{BOTTOM_BAR, Circle, PageContent, Rect, RingRegions, TOP_BAR};
use crate::model::{HANDSET_KEYS, Key, SCENE_KEYS};

pub const SETTING_KEYS: [Key; 6] = [
    Key::ScreenTimeout,
    Key::SleepTimeout,
    Key::TimeDisplay,
    Key::VolumeTicks,
    Key::AudioInfo,
    Key::VideoInfo,
];
pub const SECTION_KEYS: [Key; 8] = [
    Key::DisplayRows,
    Key::Switches,
    Key::Shortcuts,
    Key::PairEquipment,
    Key::NetworkInfo,
    Key::Remotes,
    Key::SaveDisplay,
    Key::RestoreDefaults,
];
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    pub regions: RingRegions,
    pub ring: [Key; 4],
    pub labels: [String; 4],
    pub center: Key,
}
impl Default for Ring {
    fn default() -> Self {
        Self {
            regions: Default::default(),
            ring: [Key::Mute, Key::Next, Key::Scenes, Key::Previous],
            labels: Default::default(),
            center: Key::Play,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneBindings {
    pub regions: RingRegions,
    pub tiles: [Key; 4],
    pub top_bar: Rect,
    pub bottom_bar: Rect,
    pub retry: Key,
    pub cancel: Key,
    pub top: Key,
    pub center: Key,
    pub bottom: Key,
}
impl Default for SceneBindings {
    fn default() -> Self {
        Self {
            regions: RingRegions::tiles(),
            tiles: SCENE_KEYS,
            top_bar: TOP_BAR,
            bottom_bar: BOTTOM_BAR,
            retry: Key::RetryOff,
            cancel: Key::CancelScene,
            top: Key::Home,
            center: Key::Off,
            bottom: Key::Settings,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandsetBindings {
    pub regions: RingRegions,
    pub tiles: [Key; 4],
    pub center: Key,
}
impl Default for HandsetBindings {
    fn default() -> Self {
        Self {
            regions: RingRegions::tiles(),
            tiles: HANDSET_KEYS,
            center: Key::PageBack,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewerBindings {
    pub left: Key,
    pub right: Key,
}
impl Default for ViewerBindings {
    fn default() -> Self {
        Self {
            left: Key::PageBack,
            right: Key::HandsetZoom,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeypadRegions {
    pub circles: [Circle; 9],
    pub done: Rect,
    pub transport: Rect,
}
impl Default for KeypadRegions {
    fn default() -> Self {
        Self {
            circles: [
                Circle(-112, -94, 41),
                Circle(0, -94, 42),
                Circle(112, -94, 41),
                Circle(-112, 0, 45),
                Circle(0, 0, 46),
                Circle(112, 0, 45),
                Circle(-112, 94, 41),
                Circle(0, 94, 42),
                Circle(112, 94, 41),
            ],
            done: TOP_BAR,
            transport: BOTTOM_BAR,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeypadBindings {
    pub regions: KeypadRegions,
    pub keys: [Key; 9],
    pub done: Key,
    pub transport: Key,
}
impl Default for KeypadBindings {
    fn default() -> Self {
        Self {
            regions: Default::default(),
            keys: [
                Key::NavBack,
                Key::NavUp,
                Key::NavHome,
                Key::NavLeft,
                Key::Select,
                Key::NavRight,
                Key::Previous,
                Key::NavDown,
                Key::Next,
            ],
            done: Key::Home,
            transport: Key::Play,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteBindings {
    pub regions: RingRegions,
    pub top: Key,
    pub left: Key,
    pub right: Key,
    pub bottom: Key,
    pub exit: Key,
    pub unpaired: Key,
    pub saved: Key,
    pub ready: Key,
    pub active: Key,
}
impl Default for RemoteBindings {
    fn default() -> Self {
        Self {
            regions: Default::default(),
            top: Key::ControlShield,
            left: Key::Previous,
            right: Key::Next,
            bottom: Key::Settings,
            exit: Key::Back,
            unpaired: Key::Settings,
            saved: Key::ConnectRemote,
            ready: Key::UseRemote,
            active: Key::Play,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepBindings {
    pub regions: RingRegions,
    pub arm: Key,
    pub cancel: Key,
    pub bottom: Key,
}
impl Default for StepBindings {
    fn default() -> Self {
        Self {
            regions: Default::default(),
            arm: Key::ArmStep,
            cancel: Key::CancelStep,
            bottom: Key::Quieter,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObserverBindings {
    pub bar: Rect,
    pub bottom: Key,
}
impl Default for ObserverBindings {
    fn default() -> Self {
        Self {
            bar: BOTTOM_BAR,
            bottom: Key::Settings,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkBindings {
    pub bar: Rect,
    pub back: Key,
}
impl Default for NetworkBindings {
    fn default() -> Self {
        Self {
            bar: BOTTOM_BAR,
            back: Key::PageBack,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Copy)]
pub struct MenuBindings {
    pub select: bool,
    pub back: Key,
}
impl Default for MenuBindings {
    fn default() -> Self {
        Self {
            select: true,
            back: Key::Back,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsBindings {
    pub rows: [Key; 6],
    pub sections: [Key; 8],
    pub bottom: Key,
}
impl Default for SettingsBindings {
    fn default() -> Self {
        Self {
            rows: SETTING_KEYS,
            sections: SECTION_KEYS,
            bottom: Key::PageBack,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings {
    pub layout: PageContent,
    pub home: Ring,
    pub full_remote: Key,
    pub remote_button: Rect,
    pub favorites: Ring,
    pub scenes: SceneBindings,
    pub handsets: HandsetBindings,
    pub handset: ViewerBindings,
    pub follow_player: bool,
    pub keypad: KeypadBindings,
    pub receiver: Ring,
    pub remote: RemoteBindings,
    pub step: StepBindings,
    pub observer: ObserverBindings,
    pub network: NetworkBindings,
    pub menus: [MenuBindings; 6],
    pub settings: SettingsBindings,
}
impl Default for Bindings {
    fn default() -> Self {
        Self {
            layout: Default::default(),
            home: Default::default(),
            full_remote: Key::FullRemote,
            remote_button: Rect(74, -158, 104, 50),
            favorites: Ring {
                ring: [Key::Settings, Key::Next, Key::Play, Key::Previous],
                center: Key::PageBack,
                ..Default::default()
            },
            scenes: Default::default(),
            handsets: Default::default(),
            handset: Default::default(),
            follow_player: true,
            keypad: Default::default(),
            receiver: Ring {
                ring: [Key::Mute, Key::Louder, Key::ScreenOff, Key::Quieter],
                ..Default::default()
            },
            remote: Default::default(),
            step: Default::default(),
            observer: Default::default(),
            network: Default::default(),
            menus: Default::default(),
            settings: Default::default(),
        }
    }
}

impl SettingsBindings {
    pub fn count(&self) -> usize {
        self.rows.iter().take_while(|k| **k != Key::None).count()
    }
}
