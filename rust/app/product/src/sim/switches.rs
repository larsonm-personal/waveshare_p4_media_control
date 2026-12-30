//! Simulated switch menu. The role list, usage details and local outlet
//! picker have different return paths. Draft edits survive closing the menu.
mod draft;
mod editor;
mod outlets;
mod usage;

use crate::config::{Config, SceneTarget};
pub use draft::{Draft, monitor_line};
use editor::Editor;
pub use editor::{SaveDraft, Saved};
use outlets::Picker;
pub use outlets::{Catalog, SaveOutlet};
use puck_policy::model::{Face, Key, ListWindow, Menu, Row, View};
use std::sync::Arc;
use usage::Usage;

fn window(first: i32, count: usize) -> ListWindow {
    ListWindow {
        first,
        ..ListWindow::new(count)
    }
}
fn local(title: &str, note: &str) -> Row {
    Row {
        local_only: true,
        ..Row::new(title, note, true)
    }
}
fn opened(f: &Face, key: Key) -> Option<usize> {
    let i = key.row_slot()?;
    f.menu.rows.get(i)?.opens.then_some(i)
}
#[derive(Clone, Copy)]
enum Location {
    Roles,
    Role(usize),
    Use { role: usize, index: usize },
    Outlet(usize),
}

pub struct SwitchMenu {
    cfg: Arc<Config>,
    uses: Vec<Usage>,
    picker: Picker,
    editor: Editor,
    location: Location,
    settings: ListWindow,
    role_first: i32,
    use_first: i32,
}
impl SwitchMenu {
    pub fn new(cfg: Arc<Config>, catalog: Catalog, save: Option<SaveDraft>) -> Self {
        Self {
            editor: Editor::new(&cfg, save),
            picker: Picker::new(&cfg, catalog),
            uses: Vec::new(),
            location: Location::Roles,
            settings: ListWindow::default(),
            role_first: 0,
            use_first: 0,
            cfg,
        }
    }
    fn count(&self) -> usize {
        self.cfg.switches().len() + usize::from(self.editor.enabled())
    }

    pub fn show(&self, f: &mut Face) {
        if self.editor.active() {
            return self.editor.show(f, &self.cfg);
        }
        let roles = self.cfg.switches();
        let title = match self.location {
            Location::Roles => "Switches".into(),
            Location::Role(i) => roles[i].label.clone(),
            Location::Use { index, .. } => self.uses[index].title.clone(),
            Location::Outlet(i) => return self.picker.show(f, &roles[i].label),
        };
        let mut menu = Menu {
            title,
            ..Menu::default()
        };
        let visible = f.list.first as usize..f.list.count as usize;
        for (n, row) in visible.zip(&mut menu.rows) {
            *row = match self.location {
                Location::Roles if n == roles.len() => self.editor.shortcut(),
                Location::Roles => {
                    let role = &roles[n];
                    let status = self.picker.status(&self.cfg, n);
                    Row {
                        id: role.id.clone(),
                        ..Row::new(&role.label, format!("{}  /  {status}", role.id), true)
                    }
                }
                Location::Role(role) if n == 0 && self.picker.enabled() => {
                    self.picker.shortcut(role)
                }
                Location::Role(_) => {
                    let item = &self.uses[n];
                    Row::new(&item.title, &item.note, !item.details.is_empty())
                }
                Location::Use { index, .. } => self.uses[index].details[n].clone(),
                Location::Outlet(_) => return,
            };
        }
        f.menu = menu;
    }
    pub fn open(&mut self, f: &mut Face) {
        self.location = Location::Roles;
        self.editor.close();
        self.settings = f.list;
        f.view = View::Switches;
        f.list = ListWindow::new(self.count());
        self.show(f);
    }
    pub fn close(&mut self, f: &mut Face, view: View) {
        self.editor.close();
        self.location = Location::Roles;
        f.view = view;
        f.list = self.settings;
        f.menu = Menu::default();
        self.uses.clear();
    }
    pub fn scroll(&self, f: &mut Face, rows: i32) {
        f.list.scroll(rows);
        self.show(f);
    }

    fn back_to_role(&mut self, f: &mut Face, role: usize) {
        self.location = Location::Role(role);
        f.list = window(self.use_first, self.uses.len());
    }

    fn enter(&mut self, f: &mut Face, index: usize) {
        match self.location {
            Location::Roles => {
                self.role_first = f.list.first;
                if index == self.cfg.switches().len() {
                    self.editor.open(f);
                    return;
                }
                self.location = Location::Role(index);
                let status = self.picker.status(&self.cfg, index);
                usage::describe(&mut self.uses, &self.cfg, index, &status);
                f.list = ListWindow::new(self.uses.len());
            }
            Location::Role(role) => {
                self.use_first = f.list.first;
                if index == 0 && self.picker.enabled() {
                    self.location = Location::Outlet(role);
                    self.picker.open(f, role);
                } else {
                    self.location = Location::Use { role, index };
                    f.list = ListWindow::new(self.uses[index].details.len());
                }
            }
            Location::Use { .. } | Location::Outlet(_) => {}
        }
    }

    pub fn press(&mut self, f: &mut Face, key: Key) -> Option<SceneTarget> {
        if matches!(key, Key::ScrollUp | Key::ScrollDown) {
            self.scroll(f, if key == Key::ScrollUp { -1 } else { 1 });
            return None;
        }
        if matches!(key, Key::CloseMenu | Key::Home | Key::Scenes) {
            self.close(
                f,
                match key {
                    Key::Home => View::Home,
                    Key::Scenes => View::Scenes,
                    _ => View::Settings,
                },
            );
            return None;
        }
        if self.editor.active() {
            if let Some(t) = self.editor.press(f, &self.cfg, &self.picker, key) {
                return Some(t);
            }
            if !self.editor.active() {
                f.list = window(self.role_first, self.count());
            }
        } else if let Location::Outlet(role) = self.location {
            if self.picker.press(f, key) {
                self.back_to_role(f, role);
            }
        } else if key == Key::Back {
            match self.location {
                Location::Roles => {
                    self.close(f, View::Settings);
                    return None;
                }
                Location::Role(_) => {
                    self.location = Location::Roles;
                    self.uses.clear();
                    f.list = window(self.role_first, self.count());
                }
                Location::Use { role, .. } | Location::Outlet(role) => self.back_to_role(f, role),
            }
        } else {
            let row = opened(f, key)?;
            self.enter(f, f.list.first as usize + row);
        }
        f.list_revision = f.list_revision.wrapping_add(1);
        self.show(f);
        None
    }

    pub fn reset(&mut self, cfg: Arc<Config>, outlets: Catalog) {
        let save = self.editor.save.take();
        *self = Self::new(cfg, outlets, save);
    }
}
