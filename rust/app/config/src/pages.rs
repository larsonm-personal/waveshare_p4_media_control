//! Resolve page references against the room and apply private button data.
mod export;
pub use export::{choices, keyboard_mode};

use super::{buttons::*, roles::Roles, validation::*};
use crate::prelude::*;
use puck_dial::model::*;
use puck_policy::documents::{Catalog, PageActions, Role, Writer};
use std::sync::Arc;

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct SceneHome {
    pub ring: BTreeMap<usize, Button>,
    pub center: Option<Key>,
    pub full_remote: Option<Key>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pages {
    pub bindings: Arc<Bindings>,
    pub buttons: [Button; 4],
    pub favorites: BTreeMap<usize, Button>,
    pub by_scene: BTreeMap<String, SceneHome>,
    pub shortcuts: Arc<[Shortcut]>,
    pub tile_ids: [String; 4],
}
impl Default for Pages {
    fn default() -> Self {
        Self::new(Arc::default())
    }
}
impl Pages {
    fn new(bindings: Arc<Bindings>) -> Self {
        Self {
            buttons: bindings.home.ring.map(Button::Key),
            bindings,
            favorites: BTreeMap::new(),
            by_scene: BTreeMap::new(),
            shortcuts: Arc::default(),
            tile_ids: Default::default(),
        }
    }
    pub fn button(&self, slot: usize, id: &str) -> &Button {
        self.by_scene
            .get(id)
            .and_then(|c| c.ring.get(&slot))
            .unwrap_or(&self.buttons[slot])
    }
    pub fn install(&self, face: &mut Face, id: &str) {
        let changes = self.by_scene.get(id);
        let next = changes.map(|_| id);
        face.pages = self.bindings.clone();
        face.home_scene = (!self.by_scene.is_empty()).then(|| next.unwrap_or_default().to_owned());
        if let Some(changes) = changes {
            let pages = face.pages_mut();
            for (&slot, button) in &changes.ring {
                button.apply(&mut pages.home, slot);
            }
            if let Some(value) = changes.center {
                pages.home.center = value;
            }
            if let Some(value) = changes.full_remote {
                pages.full_remote = value;
            }
        }
    }
    pub fn bind(&mut self, slot: usize, button: Button) {
        button.apply(&mut Arc::make_mut(&mut self.bindings).home, slot);
        self.buttons[slot] = button;
    }
    pub fn read(source: &Json, ids: &[&str], roles: Option<&Roles>) -> Result<Self> {
        if ids.len() > 4 {
            return Err("Too many page scenes".into());
        }
        let lookup = |name: &str| {
            let roles = roles?;
            if let Some(s) = roles.switches.iter().find(|s| s.id == name) {
                Some(if s.guarded {
                    Role::Protected
                } else {
                    Role::Switch
                })
            } else {
                roles.lighting.contains_key(name).then_some(Role::Lighting)
            }
        };
        let catalog = Catalog {
            scenes: ids,
            role: roles.map(|_| &lookup as &dyn Fn(&str) -> Option<Role>),
        };
        let mut marked;
        let public = if source["home"]
            .fields()
            .any(|(_, v)| v["ir"].contains("timings_us"))
            || source["home"]["by_scene"]
                .fields()
                .any(|(_, row)| row.fields().any(|(_, v)| v["ir"].contains("timings_us")))
        {
            marked = source.clone();
            private_signals(&mut marked["home"], false);
            &marked
        } else {
            source
        };
        let mut buf = [0; 512];
        let mut writer = Writer::new(&mut buf);
        let (bindings, actions) = inspect(public, |v| {
            let result = writer.project_pages(v, catalog);
            validate(&writer, result)
        })?;
        let mut pages = Self::new(Arc::from(bindings));
        pages.resolve_actions(source, ids, actions)?;
        Ok(pages)
    }

    fn resolve_actions(&mut self, source: &Json, ids: &[&str], actions: PageActions) -> Result<()> {
        for (slot, name) in HOME_SLOTS.into_iter().enumerate() {
            if let Some(binding) = actions.home[slot] {
                let button = Button::from_binding(
                    &source["home"][name],
                    ids,
                    binding,
                    &format!("pages.home.{name}"),
                )?;
                self.bind(slot, button);
            }
            if let Some(binding) = actions.favorites[slot] {
                let button = Button::from_binding(
                    &source["favorites"][name],
                    ids,
                    binding,
                    &format!("pages.favorites.{name}"),
                )?;
                button.apply(&mut Arc::make_mut(&mut self.bindings).favorites, slot);
                self.favorites.insert(slot, button);
            }
        }
        for (tile, scene) in actions.tiles.into_iter().enumerate() {
            if let Some(index) = scene {
                self.tile_ids[tile] = ids[index].into();
            }
        }
        for overrides in actions.by_scene {
            let id = ids[overrides.scene];
            let mut home = SceneHome {
                center: overrides.center,
                full_remote: overrides.full_remote,
                ..SceneHome::default()
            };
            for (slot, binding) in overrides.ring.into_iter().enumerate() {
                let Some(binding) = binding else { continue };
                let name = HOME_SLOTS[slot];
                let button = Button::from_binding(
                    &source["home"]["by_scene"][id][name],
                    ids,
                    binding,
                    &format!("pages.home.by_scene.{id}.{name}"),
                )?;
                home.ring.insert(slot, button);
            }
            self.by_scene.insert(id.into(), home);
        }
        let mut shortcuts = Vec::with_capacity(actions.shortcuts.len());
        for (i, shortcut) in actions.shortcuts.into_iter().enumerate() {
            let bind = Button::from_binding(
                &source["shortcuts"][i]["bind"],
                ids,
                shortcut.bind,
                &format!("pages.shortcuts[{i}].bind"),
            )?;
            shortcuts.push(Shortcut {
                trigger: shortcut.trigger,
                bind,
            });
        }
        self.shortcuts = shortcuts.into();
        Ok(())
    }
}
