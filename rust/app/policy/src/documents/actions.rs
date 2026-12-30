//! One pass over the page actions. The result is a kind and, where
//! applicable, a verified slot in a catalog owned by the caller.
use super::{Kind, ResultDoc, Value, Writer, assets::ROLES};
use crate::bindings::identifier;
use puck_dial::model::Key;
pub const DEST: &[(&str, Key)] = &[
    ("home", Key::Home),
    ("favorites", Key::Favorites),
    ("scenes", Key::Scenes),
    ("settings", Key::Settings),
    ("handsets", Key::FullRemote),
    ("keypad", Key::PlayerKeypad),
];
pub const COMMANDS: &[(&str, Key)] = &[
    ("page.back", Key::PageBack),
    ("player.home", Key::NavHome),
    ("player.back", Key::NavBack),
    ("player.up", Key::NavUp),
    ("player.down", Key::NavDown),
    ("player.left", Key::NavLeft),
    ("player.right", Key::NavRight),
    ("player.select", Key::Select),
    ("handset.zoom", Key::HandsetZoom),
];
pub const HOME: &[Key] = &[
    Key::None,
    Key::Favorites,
    Key::Scenes,
    Key::Settings,
    Key::PlayerKeypad,
    Key::Mute,
    Key::Previous,
    Key::Next,
    Key::Play,
    Key::PlayOnly,
    Key::PauseOnly,
    Key::NavHome,
    Key::NavBack,
];
use puck_dial::model::HANDSET_KEYS;
pub const LEVELS: &[&str] = &["off", "low", "medium", "high", "auto"];
/// The same action can be legal on a Home ring but invalid on a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Site {
    Simple,
    Tile,
    Ring,
    Shortcut,
    Favorite,
}

/// A standalone editor can check syntax without a room. A bound room
/// must resolve every switch and lighting reference at its original site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Switch,
    Protected,
    Lighting,
}
pub type RoleLookup<'a> = dyn Fn(&str) -> Option<Role> + 'a;
#[derive(Default, Clone, Copy)]
pub struct Catalog<'a> {
    pub scenes: &'a [&'a str],
    pub role: Option<&'a RoleLookup<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Key(Key),
    Scene(usize),
    Handset(usize),
    Light,
    Switch(bool),
    Compression(usize),
    Choose,
    Ir,
}
impl Binding {
    pub fn key(self, index: usize) -> Key {
        use puck_dial::model::{EQUIPMENT_KEYS, IR_KEYS, SCENE_KEYS};
        match self {
            Self::Key(k) => k,
            Self::Scene(n) => SCENE_KEYS[n],
            Self::Ir => IR_KEYS[index],
            _ => EQUIPMENT_KEYS[index],
        }
    }
}
fn text<'a>(obj: Value<'a>, k: &str) -> Option<&'a str> {
    obj.get(k)?.text()
}
fn named(set: &[(&str, Key)], s: Option<&str>) -> Option<Key> {
    set.iter()
        .find(|(word, _)| Some(*word) == s)
        .map(|item| item.1)
}

impl Writer<'_> {
    fn role_slot(&mut self, v: Value<'_>, path: core::fmt::Arguments<'_>) -> ResultDoc<usize> {
        ROLES
            .iter()
            .position(|s| Some(*s) == text(v, "role"))
            .ok_or_else(|| self.invalid(format_args!("Expected a handset role at {path}.role")))
    }
    pub(super) fn action_key(
        &mut self,
        v: Value<'_>,
        path: core::fmt::Arguments<'_>,
    ) -> ResultDoc<Key> {
        if let Some(key) = v.text().and_then(Key::named) {
            return Ok(key);
        }
        match text(v, "action") {
            Some("handset.open") if v.count() == 2 => {
                return Ok(HANDSET_KEYS[self.role_slot(v, path)?]);
            }
            Some("page.open") => {
                if v.count() == 2
                    && let Some(k) = named(DEST, text(v, "page"))
                {
                    return Ok(k);
                }
                return Err(self.invalid(format_args!("Expected a known page ID at {path}.page")));
            }
            Some(name) if v.count() == 1 => {
                if let Some(k) = named(COMMANDS, Some(name)) {
                    return Ok(k);
                }
            }
            _ => {}
        }
        Err(self.invalid(format_args!("Unknown button action at {path}")))
    }
    fn scene_link(
        &mut self,
        catalog: Catalog<'_>,
        v: Value<'_>,
        path: core::fmt::Arguments<'_>,
    ) -> ResultDoc<Binding> {
        if text(v, "action") != Some("scene.select") {
            return Err(self.invalid(format_args!("Expected scene.select at {path}.action")));
        }
        let Some(id) = text(v, "scene").filter(|_| v.count() == 2) else {
            return Err(self.invalid(format_args!("Expected a scene ID at {path}.scene")));
        };
        let pos = catalog
            .scenes
            .iter()
            .position(|s| *s == id)
            .ok_or_else(|| self.invalid(format_args!("Unknown scene ID at {path}.scene")))?;
        Ok(Binding::Scene(pos))
    }
    fn equipment_action(
        &mut self,
        v: Value<'_>,
        path: core::fmt::Arguments<'_>,
    ) -> ResultDoc<Binding> {
        let ha = text(v, "device") == Some("home_assistant");
        let field = if ha { "target" } else { "choose" };
        for (name, _) in v.members() {
            if !matches!(name, "device" | "action" | "value" | "label") && name != field {
                return Err(self.invalid(format_args!("Unexpected field at {path}.{name}")));
            }
        }
        if !ha && text(v, "device") != Some("denon") {
            return Err(self.invalid(format_args!("Unknown equipment role at {path}.device")));
        }
        let action = text(v, "action");
        let activate = ha && action == Some("activate_scene");
        if !activate && action != Some(if ha { "switch" } else { "compression" }) {
            return Err(self.invalid(format_args!("Unknown equipment action at {path}.action")));
        }
        if let Some(label) = v.get("label")
            && !label.text().is_some_and(|s| {
                s.len() <= 16
                    && !s.trim_matches(' ').is_empty()
                    && s.bytes().all(|b| (32..=126).contains(&b))
            })
        {
            return Err(self.invalid(format_args!(
                "Expected a short button label at {path}.label"
            )));
        }
        if ha {
            if !text(v, "target").is_some_and(|s| identifier(s) && !s.starts_with('-')) {
                return Err(self.invalid(format_args!("Expected a public role at {path}.target")));
            }
            if activate {
                if v.get("value").is_some() {
                    return Err(self.invalid(format_args!(
                        "Lighting scenes take no value at {path}.value"
                    )));
                }
                return Ok(Binding::Light);
            }
            match text(v, "value") {
                Some("on") => Ok(Binding::Switch(true)),
                Some("off") => Ok(Binding::Switch(false)),
                _ => Err(self.invalid(format_args!("Expected on or off at {path}.value"))),
            }
        } else if let Some(choose) = v.get("choose") {
            if choose.kind() != Kind::True || v.get("value").is_some() {
                return Err(self.invalid(format_args!(
                    "Set true without a fixed value at {path}.choose"
                )));
            }
            Ok(Binding::Choose)
        } else {
            LEVELS
                .iter()
                .position(|s| Some(*s) == text(v, "value"))
                .map(Binding::Compression)
                .ok_or_else(|| {
                    self.invalid(format_args!("Invalid compression level at {path}.value"))
                })
        }
    }
    pub(super) fn resolve_action(
        &mut self,
        catalog: Catalog<'_>,
        site: Site,
        path: core::fmt::Arguments<'_>,
        v: Value<'_>,
    ) -> ResultDoc<Binding> {
        match site {
            Site::Tile if v.kind() == Kind::Object => return self.scene_link(catalog, v, path),
            Site::Simple | Site::Tile => return self.action_key(v, path).map(Binding::Key),
            Site::Ring | Site::Favorite | Site::Shortcut => {}
        }
        if let Some(ir) = v.get("ir") {
            if site != Site::Ring && ir.get("timings_us").is_some() {
                return Err(self.invalid(format_args!("Use a public IR reference at {path}")));
            }
            // The product checks the catalog revision and the signal itself.
            return Ok(Binding::Ir);
        }
        if text(v, "action") == Some("handset.press") {
            let role = self.role_slot(v, path)?;
            let Some(id) = text(v, "button").filter(|_| v.count() == 3) else {
                return Err(self.invalid(format_args!(
                    "Expected just a handset role and button at {path}"
                )));
            };
            if !identifier(id) {
                return Err(self.invalid(format_args!("Invalid button ID at {path}.button")));
            }
            return Ok(Binding::Handset(role));
        }
        if v.get("device").is_some() {
            let binding = self.equipment_action(v, path)?;
            if let Some(role) = catalog.role
                && let Some(name) = text(v, "target")
            {
                let error = match binding {
                    Binding::Light if role(name) != Some(Role::Lighting) => {
                        Some("Unknown lighting scene")
                    }
                    Binding::Switch(_) if role(name) != Some(Role::Switch) => {
                        Some("Unknown or protected switch")
                    }
                    _ => None,
                };
                if let Some(reason) = error {
                    return Err(self.invalid(format_args!("{reason} at {path}.target")));
                }
            }
            return Ok(binding);
        }
        if text(v, "action") == Some("scene.select") {
            return self.scene_link(catalog, v, path);
        }
        let key = self.action_key(v, path)?;
        let extra = matches!(key, Key::PageBack | Key::Home | Key::FullRemote)
            || HANDSET_KEYS.contains(&key);
        if !HOME.contains(&key) && !(site == Site::Shortcut && extra) {
            return Err(self.invalid(format_args!("Action not available at {path}")));
        }
        if site == Site::Favorite && key == Key::Favorites {
            return Err(self.invalid(format_args!("Favorites cannot open itself at {path}")));
        }
        if site == Site::Shortcut && key == Key::None {
            return Err(self.invalid(format_args!(
                "Use a Home action or public catalog reference at {path}"
            )));
        }
        Ok(Binding::Key(key))
    }
}
