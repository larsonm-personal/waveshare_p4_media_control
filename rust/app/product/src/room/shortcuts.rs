//! Installed bindings are immutable until a confirmed edit. The desktop
//! saves synchronously. The live owner takes the latest edit with its effects.
mod catalog;
mod choices;
#[cfg(test)]
mod tests;
use crate::{
    config::{Button, Config, Equipment, Shortcut},
    prelude::*,
};
use catalog::Catalog;
pub use catalog::{HandsetChoice, HandsetMenu, Handsets};
use puck_policy::{
    model::*,
    routing,
    shortcuts::{
        Change, Context, Editor, Input, KEY_GROUPS, Modifiers as KeyModifiers, Part, Stage,
        Trigger, Write, key_name, layout,
    },
};
use std::sync::Arc;

pub type Save = Box<dyn FnMut(&[Shortcut]) -> bool>;

fn title(value: &str) -> String {
    let mut s = value.replace('_', " ");
    if let Some(c) = s.get_mut(..1) {
        c.make_ascii_uppercase();
    }
    s
}
pub fn chord(t: Trigger) -> String {
    format!("{} + {}", t.modifiers.label(), title(t.name()))
}
fn enabled(f: &Face) -> bool {
    f.restore != Restore::Confirm
        && (f.on_ring() || matches!(f.view, View::Scenes | View::Keypad | View::Settings))
}

#[derive(Default)]
pub enum Storage {
    #[default]
    ReadOnly,
    Local(Save),
    Deferred {
        dirty: bool,
    },
}

#[derive(Default)]
pub struct Shortcuts {
    bindings: Arc<[Shortcut]>,
    storage: Storage,
    catalog: Option<Box<Catalog>>,
    editor: Editor,
    previous: View,
    previous_list: ListWindow,
}

impl Shortcuts {
    pub fn installed(cfg: &Config) -> Self {
        Self {
            bindings: Arc::clone(&cfg.pages.shortcuts),
            ..Default::default()
        }
    }
    pub fn configure(&mut self, face: &mut Face, cfg: &Config, storage: Storage) {
        *self = Self::installed(cfg);
        self.storage = storage;
        face.has_shortcuts = true;
        face.sync_settings();
    }
    pub fn take_edits(&mut self) -> Option<Arc<[Shortcut]>> {
        if let Storage::Deferred { dirty } = &mut self.storage
            && std::mem::take(dirty)
        {
            return Some(Arc::clone(&self.bindings));
        }
        None
    }
    pub fn find(&self, f: &Face, trigger: Trigger) -> Option<&Button> {
        if !enabled(f) || f.read_only() {
            return None;
        }
        routing::shortcut(trigger, &self.bindings, f.screen == Screen::Awake)
    }

    fn draft_binding(&self) -> Option<&Button> {
        if let Some(i) = self.editor.selected() {
            let (_, choices) = self.catalog.as_ref()?.actions.get(self.editor.group())?;
            choices.get(i)
        } else {
            let i = self.editor.edit()?;
            Some(&self.bindings.get(i)?.bind)
        }
    }

    fn commit(&mut self, write: Write) -> bool {
        let mut next = self.bindings.to_vec();
        let remove = match write {
            Write::Remove(slot) => Some(slot),
            Write::Put { slot, remove } => {
                let (Some(trigger), Some(bind)) = (self.editor.trigger(), self.draft_binding())
                else {
                    return false;
                };
                let draft = Shortcut {
                    trigger,
                    bind: bind.clone(),
                };
                if slot == next.len() {
                    next.push(draft);
                } else if let Some(existing) = next.get_mut(slot) {
                    *existing = draft;
                } else {
                    return false;
                }
                remove
            }
        };
        if let Some(i) = remove {
            if i >= next.len() {
                return false;
            }
            next.remove(i);
        }
        match &mut self.storage {
            Storage::ReadOnly => return false,
            Storage::Local(save) => {
                if !save(&next) {
                    return false;
                }
            }
            Storage::Deferred { dirty } => *dirty = true,
        }
        self.bindings = next.into();
        true
    }

    pub fn remaining(&self, now: u64) -> u64 {
        if self.editor.stage() == Stage::Listen {
            self.editor.deadline().saturating_sub(now)
        } else {
            0
        }
    }
}

pub struct ShortcutEditor<'a> {
    pub keyboard: &'a mut Shortcuts,
    pub face: &'a mut Face,
    pub config: &'a Config,
    pub remotes: Option<&'a dyn Handsets>,
}
impl ShortcutEditor<'_> {
    fn input(&mut self, event: Input, now: u64) -> (bool, bool) {
        let f = &mut *self.face;
        let keyboard = &mut *self.keyboard;
        if matches!(keyboard.storage, Storage::ReadOnly) {
            return (false, false);
        }
        let ctx = Context {
            awake: f.screen == Screen::Awake,
            may_guide: f.has_shortcuts && enabled(f),
            choices: f.choice_list(),
            listen: true,
            rows: f.choices.rows.len(),
        };
        let (mut change, consumed) = keyboard.editor.advance(event, ctx, now, &keyboard.bindings);
        if let Change::Save(write) = change {
            let ok = keyboard.commit(write);
            change = keyboard
                .editor
                .advance(Input::Saved(ok), ctx, now, &keyboard.bindings)
                .0;
        }
        match change {
            Change::None => {}
            Change::Failed => f.choices.title = "Save failed".into(),
            _ => {
                self.show();
                if change == Change::Expired {
                    self.face.choices.title = "Timed out".into();
                }
            }
        }
        (change != Change::None, consumed)
    }
    fn show(&mut self) {
        let f = &mut *self.face;
        let keyboard = &mut *self.keyboard;
        let stage = keyboard.editor.stage();
        if stage == Stage::Closed {
            if f.view == View::Shortcuts {
                f.view = keyboard.previous;
                f.list = keyboard.previous_list;
                f.choices = Choices::default();
            }
            return;
        }
        let config = self.config;
        keyboard
            .catalog
            .get_or_insert_with(|| Box::new(Catalog::new(f, config, self.remotes)));
        if f.view != View::Shortcuts {
            keyboard.previous = f.view;
            keyboard.previous_list = f.list;
            f.view = View::Shortcuts;
        }
        f.list_revision = f.list_revision.wrapping_add(1);

        f.choices = keyboard.choices(self.config);
        f.list = ListWindow::new(f.choices.rows.len());
    }
    pub fn close(&mut self) {
        if self.keyboard.editor.stage() != Stage::Closed
            || self.keyboard.editor.deadline() != 0
            || self.face.view == View::Shortcuts
        {
            self.input(Input::Close, 0);
        }
    }
    pub fn press(&mut self, k: Key, now: u64) -> bool {
        if k == Key::Shortcuts && self.face.has_shortcuts && self.face.view == View::Settings {
            return self.input(Input::Open, now).0;
        }
        if self.face.view != View::Shortcuts {
            return false;
        }
        match k {
            Key::CloseMenu => self.close(),
            Key::Back => {
                self.input(Input::Back, now);
            }
            Key::ScrollUp => self.face.list.scroll(-1),
            Key::ScrollDown => self.face.list.scroll(1),
            _ => {
                if let Some(i) = self.face.selected_row(k) {
                    self.input(Input::Select(i), now);
                }
            }
        }
        true
    }
    pub fn capture(&mut self, t: Trigger) -> bool {
        self.input(Input::Capture(t), 0).1
    }
    pub fn guide(&mut self, open: bool) {
        self.input(Input::Guide(open), 0);
    }
    pub fn control(&mut self, down: bool, now: u64) {
        self.input(Input::Control(down), now);
    }
    pub fn tick(&mut self, now: u64) -> bool {
        let due = self.keyboard.editor.deadline();
        if (due != 0 && due <= now)
            || (self.face.view == View::Shortcuts && self.face.screen != Screen::Awake)
        {
            self.input(Input::Tick, now).0
        } else {
            false
        }
    }
}
