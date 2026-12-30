//! A page control has one location in Bindings. Reading it for export
//! must not require a mutable copy of the entire layout.
use super::{HOME, Site};
use puck_dial::model::{
    Bindings, EQUIPMENT_KEYS, HOME_SLOTS, IR_KEYS, KEYPAD_SLOTS, Key, SCENE_KEYS, TILE_SLOTS,
};

pub struct Control {
    pub page: &'static str,
    pub name: &'static str,
    pub choices: &'static [Key],
    pub(super) site: Site,
    pub index: usize,
    read: fn(&Bindings) -> Key,
    update: fn(&mut Bindings, Key),
}
impl Control {
    pub fn key(&self, bindings: &Bindings) -> Key {
        (self.read)(bindings)
    }
    pub(super) fn set(&self, bindings: &mut Bindings, key: Key) {
        (self.update)(bindings, key);
    }
    pub fn ring(&self) -> bool {
        self.site == Site::Ring
    }
    pub fn tile(&self) -> bool {
        self.site == Site::Tile
    }

    pub(super) fn accepts(&self, action: Key) -> bool {
        self.choices.contains(&action)
            || self.ring()
                && (SCENE_KEYS.contains(&action)
                    || IR_KEYS[self.index] == action
                    || EQUIPMENT_KEYS[self.index] == action)
    }
}

pub(super) fn field_at(page: &str, name: &str) -> Option<&'static Control> {
    FIELDS.iter().find(|f| f.page == page && f.name == name)
}

const TRANSPORT: &[Key] = &[Key::Play, Key::PlayOnly, Key::PauseOnly, Key::None];
const REMOTE: &[Key] = &[
    Key::FullRemote,
    Key::ReceiverHandset,
    Key::TvHandset,
    Key::DiscHandset,
    Key::ShieldHandset,
    Key::None,
];
const HANDSET_TILES: &[Key] = &[
    Key::None,
    Key::ReceiverHandset,
    Key::TvHandset,
    Key::DiscHandset,
    Key::ShieldHandset,
];
const SCENES: &[Key] = &[
    Key::None,
    Key::Scene1,
    Key::Scene2,
    Key::Scene3,
    Key::Scene4,
];
const KEYPAD: &[Key] = &[
    Key::None,
    Key::NavBack,
    Key::NavHome,
    Key::Previous,
    Key::Next,
    Key::NavUp,
    Key::NavDown,
    Key::NavLeft,
    Key::NavRight,
    Key::Select,
];
const VOLUME: &[Key] = &[
    Key::Mute,
    Key::Louder,
    Key::Quieter,
    Key::ScreenOff,
    Key::None,
];

// Declare each path once so import, export and the editor agree.
macro_rules! button {
    ($page:literal, $name:literal, $choices:expr, $($path:tt)+) => {
        Control {
            page: $page,
            name: $name,
            choices: $choices,
            site: Site::Simple,
            index: 0,
            read: |b| b.$($path)+,
            update: |b, key| b.$($path)+ = key,
        }
    };
}

macro_rules! indexed {
    ($page:literal, $names:ident, $choices:ident, $site:ident, $group:ident.$keys:ident[$slot:literal]) => {
        Control {
            page: $page,
            name: $names[$slot],
            choices: $choices,
            site: Site::$site,
            index: $slot,
            read: |b| b.$group.$keys[$slot],
            update: |b, key| b.$group.$keys[$slot] = key,
        }
    };
}

pub static FIELDS: &[Control] = &[
    indexed!("home", HOME_SLOTS, HOME, Ring, home.ring[0]),
    indexed!("home", HOME_SLOTS, HOME, Ring, home.ring[1]),
    indexed!("home", HOME_SLOTS, HOME, Ring, home.ring[2]),
    indexed!("home", HOME_SLOTS, HOME, Ring, home.ring[3]),
    button!("home", "full_remote", REMOTE, full_remote),
    button!("home", "center", TRANSPORT, home.center),
    button!("favorites", "center", &[Key::PageBack], favorites.center),
    button!(
        "handset",
        "left",
        &[Key::PageBack, Key::HandsetZoom],
        handset.left
    ),
    button!(
        "handset",
        "right",
        &[Key::PageBack, Key::HandsetZoom],
        handset.right
    ),
    indexed!(
        "handsets",
        TILE_SLOTS,
        HANDSET_TILES,
        Simple,
        handsets.tiles[0]
    ),
    indexed!(
        "handsets",
        TILE_SLOTS,
        HANDSET_TILES,
        Simple,
        handsets.tiles[1]
    ),
    indexed!(
        "handsets",
        TILE_SLOTS,
        HANDSET_TILES,
        Simple,
        handsets.tiles[2]
    ),
    indexed!(
        "handsets",
        TILE_SLOTS,
        HANDSET_TILES,
        Simple,
        handsets.tiles[3]
    ),
    button!("handsets", "center", &[Key::PageBack], handsets.center),
    indexed!("scenes", TILE_SLOTS, SCENES, Tile, scenes.tiles[0]),
    indexed!("scenes", TILE_SLOTS, SCENES, Tile, scenes.tiles[1]),
    indexed!("scenes", TILE_SLOTS, SCENES, Tile, scenes.tiles[2]),
    indexed!("scenes", TILE_SLOTS, SCENES, Tile, scenes.tiles[3]),
    button!("scenes", "top", &[Key::Home, Key::Settings], scenes.top),
    button!(
        "scenes",
        "bottom",
        &[Key::Home, Key::Settings],
        scenes.bottom
    ),
    button!("scenes", "center", &[Key::Off, Key::None], scenes.center),
    button!("scenes", "retry", &[Key::RetryOff, Key::None], scenes.retry),
    button!(
        "scenes",
        "cancel",
        &[Key::CancelScene, Key::None],
        scenes.cancel
    ),
    indexed!("keypad", KEYPAD_SLOTS, KEYPAD, Simple, keypad.keys[0]),
    indexed!("keypad", KEYPAD_SLOTS, KEYPAD, Simple, keypad.keys[1]),
    indexed!("keypad", KEYPAD_SLOTS, KEYPAD, Simple, keypad.keys[2]),
    indexed!("keypad", KEYPAD_SLOTS, KEYPAD, Simple, keypad.keys[3]),
    indexed!("keypad", KEYPAD_SLOTS, KEYPAD, Simple, keypad.keys[4]),
    indexed!("keypad", KEYPAD_SLOTS, KEYPAD, Simple, keypad.keys[5]),
    indexed!("keypad", KEYPAD_SLOTS, KEYPAD, Simple, keypad.keys[6]),
    indexed!("keypad", KEYPAD_SLOTS, KEYPAD, Simple, keypad.keys[7]),
    indexed!("keypad", KEYPAD_SLOTS, KEYPAD, Simple, keypad.keys[8]),
    button!("keypad", "done", &[Key::Home, Key::PageBack], keypad.done),
    button!("keypad", "transport", TRANSPORT, keypad.transport),
    indexed!("receiver", HOME_SLOTS, VOLUME, Simple, receiver.ring[0]),
    indexed!("receiver", HOME_SLOTS, VOLUME, Simple, receiver.ring[1]),
    indexed!("receiver", HOME_SLOTS, VOLUME, Simple, receiver.ring[2]),
    indexed!("receiver", HOME_SLOTS, VOLUME, Simple, receiver.ring[3]),
    button!(
        "remote",
        "top",
        &[Key::ControlShield, Key::None],
        remote.top
    ),
    button!(
        "remote",
        "left",
        &[Key::Previous, Key::Next, Key::None],
        remote.left
    ),
    button!(
        "remote",
        "right",
        &[Key::Previous, Key::Next, Key::None],
        remote.right
    ),
    button!("remote", "bottom", &[Key::Settings], remote.bottom),
    button!("remote", "exit", &[Key::Back], remote.exit),
    button!("remote", "unpaired", &[Key::Settings], remote.unpaired),
    button!("remote", "saved", &[Key::ConnectRemote], remote.saved),
    button!("remote", "ready", &[Key::UseRemote], remote.ready),
    button!("remote", "active", &[Key::Play, Key::None], remote.active),
    button!("step", "arm", &[Key::ArmStep, Key::None], step.arm),
    button!("step", "cancel", &[Key::CancelStep], step.cancel),
    button!("step", "bottom", &[Key::Quieter], step.bottom),
    button!(
        "observer",
        "bottom",
        &[Key::Settings, Key::None],
        observer.bottom
    ),
    button!("network", "back", &[Key::PageBack], network.back),
    button!(
        "settings",
        "bottom",
        &[Key::Home, Key::Scenes, Key::PageBack],
        settings.bottom
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_control_has_a_unique_name_and_its_own_binding() {
        let mut bindings = Box::<Bindings>::default();
        for (i, field) in FIELDS.iter().enumerate() {
            let before = FIELDS.iter().map(|f| f.key(&bindings)).collect::<Vec<_>>();
            assert!(field.accepts(before[i]), "{}.{}", field.page, field.name);
            assert!(std::ptr::eq(
                field,
                field_at(field.page, field.name).unwrap()
            ));
            let new = if before[i] == Key::None {
                Key::Play
            } else {
                Key::None
            };
            field.set(&mut bindings, new);
            for (j, other) in FIELDS.iter().enumerate() {
                assert_eq!(other.key(&bindings), if i == j { new } else { before[j] });
            }
            field.set(&mut bindings, before[i]);
        }
    }
}
