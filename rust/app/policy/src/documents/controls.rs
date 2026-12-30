//! Validate a page document against a private copy of the layout.
//! Return both the dial keys and any actions that need product data.
mod catalog;
use super::{Kind, MENUS, ResultDoc, Value, Writer, actions::*, geometry::Layout};
use crate::model::{Bindings, HOME_SLOTS, Key, MenuBindings, SECTION_KEYS, SETTING_KEYS};
use crate::shortcuts::Shortcut;
use catalog::field_at;
pub use catalog::{Control, FIELDS};
use core::fmt;

pub const ROWS: &[Key] = &SETTING_KEYS;
pub const SECTIONS: &[Key] = &SECTION_KEYS;

/// An omitted slot inherits Home. An explicit Key::None hides the button.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct HomeActions {
    pub scene: usize,
    pub ring: [Option<Binding>; 4],
    pub center: Option<Key>,
    pub full_remote: Option<Key>,
}

/// Ordinary controls are already installed in Bindings. Keep the catalog
/// references needed to recover labels, IR data and stable scene IDs.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct PageActions {
    pub home: [Option<Binding>; 4],
    pub favorites: [Option<Binding>; 4],
    pub tiles: [Option<usize>; 4],
    pub by_scene: Vec<HomeActions>,
    pub shortcuts: Vec<Shortcut<Binding>>,
}

impl Writer<'_> {
    fn order(
        &mut self,
        list: Value<'_>,
        name: &str,
        allowed: &[Key],
        out: &mut [Key],
    ) -> ResultDoc {
        out.fill(Key::None);
        if list.kind() != Kind::Array || !(1..=allowed.len()).contains(&list.count()) {
            let max = allowed.len();
            return Err(self.invalid(format_args!(
                "Expected one to {max} entries at pages.settings.{name}"
            )));
        }
        for (i, value) in list.elements().enumerate() {
            let action = self.action_key(value, format_args!("pages.settings.{name}[{i}]"))?;
            if !allowed.contains(&action) || out[..i].contains(&action) {
                return Err(self.invalid(format_args!(
                    "Invalid or repeated setting at pages.settings.{name}[{i}]"
                )));
            }
            out[i] = action;
        }
        Ok(())
    }
    fn menus(&mut self, layout: &mut Layout, rows: Value<'_>) -> ResultDoc {
        if rows.kind() != Kind::Array {
            return Err(self.invalid(format_args!("Expected a list at pages.menus")));
        }
        for (i, row) in rows.elements().enumerate() {
            if row.kind() != Kind::Object
                || row.count() != 3 + usize::from(row.get("list").is_some())
                || ["source", "row", "back"]
                    .iter()
                    .any(|k| row.get(k).is_none())
            {
                return Err(self.invalid(format_args!(
                    "Expected source, row and back at pages.menus[{i}]"
                )));
            }
            let source = row.get("source").and_then(Value::text);
            let slot = MENUS
                .iter()
                .position(|k| Some(*k) == source)
                .filter(|s| !layout.menus.contains(&Some(*s)))
                .ok_or_else(|| {
                    self.invalid(format_args!(
                        "Unknown or repeated menu at pages.menus[{i}].source"
                    ))
                })?;
            layout.menus[i] = Some(slot);
            if let Some(list) = row.get("list") {
                self.list_edits(layout, Some(slot), list, format_args!("pages.menus[{i}]"))?;
            }
            let select = match row.get("row").and_then(Value::text) {
                Some("menu.select") => true,
                Some("none") => false,
                _ => {
                    return Err(self.invalid(format_args!(
                        "Expected menu.select or none at pages.menus[{i}].row"
                    )));
                }
            };
            let back = match row.get("back").and_then(Value::text) {
                Some("menu.back") => Key::Back,
                Some("menu.close") => Key::CloseMenu,
                _ => {
                    return Err(self.invalid(format_args!("Keep an exit at pages.menus[{i}].back")));
                }
            };
            layout.bindings.menus[slot] = MenuBindings { select, back };
        }
        Ok(())
    }
    fn bound(
        &mut self,
        catalog: Catalog<'_>,
        field: &Control,
        path: fmt::Arguments<'_>,
        raw: Value<'_>,
    ) -> ResultDoc<(Binding, Key)> {
        let binding = match (field.page, field.name, raw.text()) {
            // Compact player names in older keypad files are not page destinations.
            (
                "keypad",
                "top_left" | "top_right" | "bottom_left" | "bottom_right",
                Some(k @ ("home" | "back")),
            ) => Binding::Key(if k == "home" {
                Key::NavHome
            } else {
                Key::NavBack
            }),
            _ => self.resolve_action(catalog, field.site, path, raw)?,
        };
        let action = binding.key(field.index);
        if !field.accepts(action) {
            return Err(self.invalid(format_args!("Action not available at {path}")));
        }
        Ok((binding, action))
    }

    fn scene_homes(
        &mut self,
        layout: &mut Layout,
        entries: Value<'_>,
        catalog: Catalog<'_>,
    ) -> ResultDoc {
        if entries.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at pages.home.by_scene")));
        }
        for (id, page) in entries.members() {
            let scene = catalog
                .scenes
                .iter()
                .position(|name| *name == id)
                .ok_or_else(|| {
                    self.invalid(format_args!("Unknown scene at pages.home.by_scene.{id}"))
                })?;
            if page.kind() != Kind::Object {
                return Err(self.invalid(format_args!(
                    "Expected Home actions at pages.home.by_scene.{id}"
                )));
            }
            // An empty override is meaningful. It keeps scene identity even
            // when every displayed binding is inherited from ordinary Home.
            let mut overrides = HomeActions {
                scene,
                ..Default::default()
            };
            for (name, raw) in page.members() {
                let path = format_args!("pages.home.by_scene.{id}.{name}");
                let field = field_at("home", name)
                    .ok_or_else(|| self.invalid(format_args!("Unknown Home position at {path}")))?;
                let (binding, key) = self.bound(catalog, field, path, raw)?;
                if field.ring() {
                    overrides.ring[field.index] = Some(binding);
                } else if name == "center" {
                    overrides.center = Some(key);
                } else {
                    overrides.full_remote = Some(key);
                }
            }
            layout.actions.by_scene.push(overrides);
        }
        Ok(())
    }

    fn favorite(
        &mut self,
        layout: &mut Layout,
        name: &str,
        value: Value<'_>,
        catalog: Catalog<'_>,
    ) -> ResultDoc {
        let index = HOME_SLOTS
            .iter()
            .position(|&slot| slot == name)
            .ok_or_else(|| {
                self.invalid(format_args!("Unknown button position in pages.favorites"))
            })?;
        let path = format_args!("pages.favorites.{name}");
        let binding = self.resolve_action(catalog, Site::Favorite, path, value)?;
        layout.bindings.favorites.ring[index] = binding.key(index);
        if !matches!(binding, Binding::Key(_)) {
            layout.actions.favorites[index] = Some(binding);
        }
        Ok(())
    }

    fn page_field(
        &mut self,
        layout: &mut Layout,
        catalog: Catalog<'_>,
        page: &str,
        name: &str,
        value: Value<'_>,
    ) -> ResultDoc {
        if (page, name) == ("settings", "list") {
            return self.list_edits(layout, None, value, format_args!("pages.settings"));
        }
        if self.content_field(page, name, value)? {
            super::content::apply(&mut layout.bindings.layout, page, name, value);
            return Ok(());
        }

        match (page, name) {
            ("settings", "rows") => {
                self.order(value, name, ROWS, &mut layout.bindings.settings.rows)
            }
            ("settings", "sections") => self.order(
                value,
                name,
                SECTIONS,
                &mut layout.bindings.settings.sections,
            ),
            ("keypad", "keyboard") => {
                layout.bindings.follow_player = match value.text() {
                    Some("follow player") => true,
                    Some("off") => false,
                    _ => {
                        return Err(self.invalid(format_args!(
                            "Expected follow player or off at pages.keypad.keyboard"
                        )));
                    }
                };
                Ok(())
            }
            ("playback", "buttons") if value.kind() == Kind::Array && value.count() == 0 => Ok(()),
            ("playback", _) => Err(self.invalid(format_args!(
                "Expected no controls at pages.playback.buttons"
            ))),
            ("home", "by_scene") => self.scene_homes(layout, value, catalog),
            ("favorites", key) if !matches!(key, "center" | "regions") => {
                self.favorite(layout, key, value, catalog)
            }
            (_, "regions") if page != "settings" => self.regions(layout, page, value),
            _ => {
                let field = field_at(page, name).ok_or_else(|| {
                    self.invalid(format_args!("Unknown button position in pages.{page}"))
                })?;
                let path = format_args!("pages.{page}.{name}");
                let (binding, action) = self.bound(catalog, field, path, value)?;
                field.set(&mut layout.bindings, action);
                if field.ring() && !matches!(binding, Binding::Key(_)) {
                    layout.actions.home[field.index] = Some(binding);
                } else if field.tile()
                    && let Binding::Scene(scene) = binding
                {
                    layout.actions.tiles[field.index] = Some(scene);
                }
                Ok(())
            }
        }
    }

    fn page(
        &mut self,
        layout: &mut Layout,
        catalog: Catalog<'_>,
        page: &str,
        entries: Value<'_>,
    ) -> ResultDoc {
        match page {
            "menus" => return self.menus(layout, entries),
            "shortcuts" => {
                layout.actions.shortcuts = self.shortcuts(entries, catalog)?;
                return Ok(());
            }
            "playback" => {}
            _ if !FIELDS.iter().any(|s| s.page == page) => {
                return Err(self.invalid(format_args!("Unknown page in pages")));
            }
            _ => {}
        }
        if entries.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at pages.{page}")));
        }
        if page == "favorites" && entries.get("center").is_none() {
            return Err(self.invalid(format_args!("Keep page.back at pages.favorites.center")));
        }
        if page == "handset" && (entries.get("left").is_none() || entries.get("right").is_none()) {
            return Err(self.invalid(format_args!("Keep both controls at pages.handset")));
        }
        for (name, value) in entries.members() {
            self.page_field(layout, catalog, page, name, value)?;
        }
        Ok(())
    }

    fn unique_controls(&mut self, bindings: &Bindings) -> ResultDoc {
        if bindings
            .receiver
            .ring
            .iter()
            .filter(|&&k| k == Key::ScreenOff)
            .count()
            != 1
        {
            return Err(self.invalid(format_args!("Keep one screen off button on pages.receiver")));
        }
        for (i, field) in FIELDS.iter().enumerate() {
            let action = field.key(bindings);
            if action == Key::None {
                continue;
            }
            let Some(previous) = FIELDS[..i]
                .iter()
                .find(|prev| prev.page == field.page && prev.key(bindings) == action)
            else {
                continue;
            };
            let prior = previous.name;
            let msg = match field.page {
                "handset" => "Keep one Back and one zoom action at pages.handset",
                "handsets" => "Repeated handset role in pages.handsets",
                "scenes" if matches!(field.name, "top" | "bottom") => {
                    "Keep home and settings on opposite sides of pages.scenes."
                }
                "scenes" => {
                    return Err(self.invalid(format_args!(
                        "Repeated scene selection in pages.scenes.{} and pages.scenes.{prior}",
                        field.name
                    )));
                }
                "receiver" => "Repeated button in pages.receiver",
                "keypad" if !matches!(field.name, "done" | "transport") => {
                    "Repeated button in pages.keypad."
                }
                "remote" if matches!(field.name, "left" | "right") => {
                    "Repeated button in pages.remote"
                }
                _ => continue,
            };
            return Err(self.invalid(format_args!("{msg}")));
        }
        Ok(())
    }

    pub fn project_pages(
        &mut self,
        doc: Value<'_>,
        catalog: Catalog<'_>,
    ) -> ResultDoc<(Box<Bindings>, PageActions)> {
        self.used = 0;
        if doc.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at pages")));
        }
        if catalog.scenes.len() > 4 {
            return Err(self.invalid(format_args!("Invalid page defaults.")));
        }
        let mut layout = Layout::default();
        for (page, entries) in doc.members() {
            self.page(&mut layout, catalog, page, entries)?;
        }
        self.unique_controls(&layout.bindings)?;
        self.geometry(&layout, catalog.scenes)?;
        Ok((layout.bindings, layout.actions))
    }
}
