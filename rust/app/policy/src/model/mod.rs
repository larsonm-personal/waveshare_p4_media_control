//! Visible dial state. A clone shares the read-only layout. Device sessions,
//! callbacks, command payloads and credentials stay with their owners.
pub use crate::menu::{Restore, Save as DisplaySave, Tab as View};
use std::sync::{Arc, OnceLock};
mod keys;
pub use keys::*;
mod layout;
pub use layout::*;
mod media;
pub use media::*;
mod display;
pub use display::{Power, Screen, Settings};
mod lists;
pub use lists::{Choices, ListWindow, Menu, MenuSource, Row, SettingList};

fn default_pages() -> Arc<Bindings> {
    static PAGES: OnceLock<Arc<Bindings>> = OnceLock::new();
    PAGES.get_or_init(|| Arc::new(Bindings::default())).clone()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RemoteState {
    #[default]
    Unpaired,
    Saved,
    Ready,
    Active,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SceneTile {
    pub label: String,
    pub icon: Scene,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkInfo {
    pub ssid: String,
    pub ip: String,
    pub webmin: String,
    pub hint: String,
    pub bars: i32,
}
impl Default for NetworkInfo {
    fn default() -> Self {
        Self {
            ssid: Default::default(),
            ip: Default::default(),
            webmin: Default::default(),
            hint: Default::default(),
            bars: -1,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overlay {
    pub slot: u32,
    pub serial: u32,
    pub installed: [bool; 4],
    pub title: String,
    pub feedback: String,
    pub scale: String,
    pub bounds: Rect,
    pub min_x: i32,
    pub max_x: i32,
    pub step: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub outline: Vec<crate::regions::Point>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub handsets: [bool; 4],
    pub overlay: Option<Overlay>,
    pub screen: Screen,
    pub view: View,
    pub remote: RemoteState,
    pub highlight: Key,
    pub active: Scene,
    pub preset: String,
    pub can_turn_off: bool,
    pub can_retry_off: bool,
    pub scene_pending: bool,
    pub home_scene: Option<String>,
    pub settings: Settings,
    pub network: Option<NetworkInfo>,
    pub display_save: DisplaySave,
    pub restore: Restore,
    pub reset_stock_files: bool,
    pub list: ListWindow,
    pub menu: Menu,
    pub choices: Choices,
    pub list_revision: u32,
    pub has_shortcuts: bool,
    pub has_pairing: bool,
    pub has_switches: bool,
    pub has_remotes: bool,
    pub observer_settings: bool,
    pub observer: String,
    pub media_format: String,
    pub step_action: Key,
    pub volume_only: bool,
    pub standalone_keypad: bool,
    pub controls: Controls,
    pub player_filter: PlayerFilter,
    pub pages: Arc<Bindings>,
    pub equipment_block: [Option<&'static str>; 4],
    pub scene_tiles: [SceneTile; 4],
    pub muted: bool,
    pub playing: bool,
    pub playback_known: bool,
    pub notice: String,
    pub warning: bool,
    pub source: String,
    pub volume: String,
    pub units: String,
    pub audio: String,
    pub video: String,
    pub detail: String,
    pub time: String,
    pub level: i32,
    pub elapsed_seconds: u64,
    pub remaining_seconds: u64,
    pub progress: i32,
    pub build_label: &'static str,
}
impl Default for Face {
    fn default() -> Self {
        Self {
            handsets: Default::default(),
            overlay: Default::default(),
            screen: Default::default(),
            view: Default::default(),
            remote: Default::default(),
            highlight: Default::default(),
            active: Default::default(),
            preset: Default::default(),
            can_turn_off: Default::default(),
            can_retry_off: Default::default(),
            scene_pending: Default::default(),
            home_scene: Default::default(),
            settings: Default::default(),
            network: Default::default(),
            display_save: DisplaySave::Hidden,
            restore: Restore::Hidden,
            reset_stock_files: Default::default(),
            list: ListWindow::new(6),
            menu: Default::default(),
            choices: Default::default(),
            list_revision: Default::default(),
            has_shortcuts: Default::default(),
            has_pairing: Default::default(),
            has_switches: Default::default(),
            has_remotes: Default::default(),
            observer_settings: Default::default(),
            observer: Default::default(),
            media_format: Default::default(),
            step_action: Default::default(),
            volume_only: Default::default(),
            standalone_keypad: Default::default(),
            controls: Default::default(),
            player_filter: Default::default(),
            pages: default_pages(),
            equipment_block: [Some("No link"); 4],
            scene_tiles: Default::default(),
            muted: Default::default(),
            playing: Default::default(),
            playback_known: Default::default(),
            notice: Default::default(),
            warning: Default::default(),
            source: Default::default(),
            volume: "--".into(),
            units: Default::default(),
            audio: Default::default(),
            video: Default::default(),
            detail: Default::default(),
            time: Default::default(),
            level: Default::default(),
            elapsed_seconds: Default::default(),
            remaining_seconds: Default::default(),
            progress: -1,
            build_label: option_env!("PUCK_BUILD_LABEL").unwrap_or("Build (local)"),
        }
    }
}

impl Face {
    pub fn has_handsets(&self) -> bool {
        self.handsets.contains(&true)
    }
    pub fn read_only(&self) -> bool {
        !self.observer.is_empty()
    }
    pub fn on_ring(&self) -> bool {
        matches!(self.view, View::Home | View::Favorites)
    }
    pub fn active_ring(&self) -> &Ring {
        if self.view == View::Favorites {
            &self.pages.favorites
        } else {
            &self.pages.home
        }
    }
    pub fn pages_mut(&mut self) -> &mut Bindings {
        Arc::make_mut(&mut self.pages)
    }
    pub fn set_ir(&mut self, slot: usize, label: &str) {
        let home = &mut self.pages_mut().home;
        home.labels[slot] = label.to_owned();
        home.ring[slot] = IR_KEYS[slot];
    }
}
