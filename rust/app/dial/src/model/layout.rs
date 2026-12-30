//! Logical page geometry and labels. All coordinates are relative to
//! the center of the display. Zero width suppresses a readout.
use crate::gestures::RADIUS;
mod bindings;
mod content;
mod geometry;
pub use bindings::*;
pub use content::*;
pub use geometry::*;
pub const DIAMETER: i32 = RADIUS * 2;
pub const TOP_BAR: Rect = Rect(0, -178, 184, 54);
pub const BOTTOM_BAR: Rect = Rect(0, 178, 184, 54);
pub const HUB: i32 = 137;
pub const HOME_SLOTS: [&str; 4] = ["top", "right", "bottom", "left"];
pub const TILE_SLOTS: [&str; 4] = ["top_left", "top_right", "bottom_left", "bottom_right"];
pub const HANDSET_ROLES: [&str; 4] = ["receiver", "tv", "disc", "shield"];
pub const KEYPAD_SLOTS: [&str; 9] = [
    "top_left",
    "up",
    "top_right",
    "left",
    "center",
    "right",
    "bottom_left",
    "down",
    "bottom_right",
];
pub const MENU_NAMES: [&str; 6] = [
    "switches",
    "ir",
    "compression",
    "shortcuts",
    "pairing",
    "bluetooth",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RingRegions {
    pub center: i32,
    pub sectors: [Sector; 4],
}
impl Default for RingRegions {
    fn default() -> Self {
        Self {
            center: HUB,
            sectors: [(315, 45), (45, 135), (135, 225), (225, 315)]
                .map(|(a, b)| Sector(HUB, RADIUS, a, b)),
        }
    }
}
impl RingRegions {
    pub fn tiles() -> Self {
        Self {
            center: 76,
            sectors: [(270, 0), (0, 90), (180, 270), (90, 180)]
                .map(|(a, b)| Sector(76, RADIUS, a, b)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Copy)]
pub struct Theme {
    pub text: u32,
    pub secondary: u32,
    pub accent: u32,
    pub warning: u32,
    pub background: Option<u32>,
    pub button: Option<u32>,
    pub highlight: Option<u32>,
    pub track: Option<u32>,
    pub on_accent: Option<u32>,
    pub border: Option<u32>,
    pub label_size: i32,
    pub scene_size: i32,
    pub readout_size: i32,
    pub button_radius: i32,
    pub progress_height: i32,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            text: 0xf0f5f9,
            secondary: 0x9baeba,
            accent: 0x77f2ce,
            warning: 0xff937c,
            background: None,
            button: None,
            highlight: None,
            track: None,
            on_accent: None,
            border: None,
            label_size: 18,
            scene_size: 22,
            readout_size: 48,
            button_radius: 27,
            progress_height: 5,
        }
    }
}
