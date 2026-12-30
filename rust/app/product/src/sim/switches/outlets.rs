//! Select a free outlet locally. A confirmation contains the exact
//! proposed assignment and the original list, including its scroll offset.
use super::{local, opened};
use crate::config::{Config, wheel::SwitchLink};
use puck_policy::model::{Face, Key, ListWindow, Menu, Row};
type Outlet = Option<usize>;
pub type SaveOutlet = Box<dyn FnMut(usize, Outlet, Outlet) -> bool>;
#[derive(Default)]
pub struct Catalog {
    pub labels: Vec<String>,
    pub assigned: Vec<Outlet>,
    pub save: Option<SaveOutlet>,
}

struct Confirmation {
    next: Outlet,
    choices: ListWindow,
    row: usize,
    failed: bool,
}

#[derive(Default)]
pub(super) struct Picker {
    catalog: Catalog,
    role: usize,
    choices: Vec<Outlet>,
    confirmation: Option<Confirmation>,
}

impl Picker {
    pub(super) fn new(cfg: &Config, mut catalog: Catalog) -> Self {
        if cfg.switch_links.is_empty() && catalog.labels.is_empty() && !cfg.switches().is_empty() {
            catalog.labels = [
                "Media rack",
                "Media rack",
                "Reading lamp",
                "Side table",
                "Cabinet",
            ]
            .map(String::from)
            .into();
            catalog.assigned = vec![None; cfg.switches().len()];
        }
        Self {
            catalog,
            ..Default::default()
        }
    }
    pub(super) fn enabled(&self) -> bool {
        !self.catalog.labels.is_empty()
    }
    fn name(&self, index: Outlet) -> String {
        index.map_or_else(
            || "Unlinked".into(),
            |i| format!("#{}  {}", i + 1, self.catalog.labels[i]),
        )
    }
    pub(super) fn status(&self, cfg: &Config, slot: usize) -> String {
        if !self.enabled() {
            return match cfg.switch_links.get(slot) {
                Some(SwitchLink::Linked) => "Link saved",
                Some(SwitchLink::Invalid) => "Check links",
                _ => "Unlinked",
            }
            .into();
        }
        self.catalog.assigned[slot].map_or_else(
            || "Unlinked".into(),
            |i| {
                format!(
                    "{} #{}",
                    if self.catalog.save.is_some() {
                        "Saved"
                    } else {
                        "Demo"
                    },
                    i + 1
                )
            },
        )
    }
    pub(super) fn shortcut(&self, slot: usize) -> Row {
        let current = self.catalog.assigned[slot];
        let source = match (self.catalog.save.is_some(), current.is_some()) {
            (true, true) => "Link saved",
            (true, false) => "Local file",
            (false, true) => "Demo link",
            _ => "Demo only",
        };
        Row::new(
            if current.is_some() {
                self.name(current)
            } else {
                "Link outlet".into()
            },
            format!("Switch state  /  {source}"),
            true,
        )
    }
    pub(super) fn open(&mut self, f: &mut Face, slot: usize) {
        self.role = slot;
        self.confirmation = None;
        self.choices.clear();
        if self.catalog.assigned[slot].is_some() {
            self.choices.push(None);
        }
        for i in 0..self.catalog.labels.len() {
            if !self.catalog.assigned.contains(&Some(i)) {
                self.choices.push(Some(i));
            }
        }
        f.list = ListWindow::new(self.choices.len().max(1));
    }
    pub(super) fn show(&self, f: &mut Face, role: &str) {
        let current = self.catalog.assigned[self.role];
        let menu = &mut f.menu;
        *menu = Menu::default();
        let persistent = self.catalog.save.is_some();
        if let Some(confirm) = &self.confirmation {
            let next = confirm.next;
            menu.title = if next.is_none() {
                "Unlink outlet?"
            } else if current.is_some() {
                "Replace outlet?"
            } else {
                "Link outlet?"
            }
            .into();
            menu.rows[0] = Row::new(role, format!("Current  /  {}", self.name(current)), false);
            menu.rows[1] = Row::new(
                if next.is_some() {
                    self.name(next)
                } else {
                    "Remove link".into()
                },
                if persistent {
                    "Local settings"
                } else {
                    "This session only"
                },
                false,
            );
            if confirm.row == 3 {
                menu.rows[2] = Row::new("Feedback", "Switch state", false);
            }
            menu.rows[confirm.row] = if confirm.failed {
                local("Save failed. Retry", "Check local settings")
            } else {
                local(
                    if next.is_some() {
                        "Confirm link"
                    } else {
                        "Confirm unlink"
                    },
                    "No power command",
                )
            };
            return;
        }
        menu.title = if current.is_some() {
            "Change outlet"
        } else {
            "Link outlet"
        }
        .into();
        if self.choices.is_empty() {
            menu.rows[0] = Row::new("No free outlets", "Unlink another switch first", false);
        }
        for (row, &choice) in menu
            .rows
            .iter_mut()
            .zip(self.choices.iter().skip(f.list.first as usize))
        {
            *row = if choice.is_none() {
                Row::new("Unlink outlet", self.name(current), true)
            } else {
                Row::new(
                    self.name(choice),
                    if persistent {
                        "Home Assistant  /  Local list"
                    } else {
                        "Simulated outlet"
                    },
                    true,
                )
            };
        }
    }
    pub(super) fn press(&mut self, f: &mut Face, key: Key) -> bool {
        if key == Key::Back {
            let Some(confirm) = self.confirmation.take() else {
                return true;
            };
            f.list = confirm.choices;
            return false;
        }
        let Some(row) = opened(f, key) else {
            return false;
        };
        let Some(confirm) = &mut self.confirmation else {
            let Some(&next) = self.choices.get(f.list.first as usize + row) else {
                return false;
            };
            // A double tap in one spot cannot confirm an assignment.
            let confirm_row = if row == 2 { 3 } else { 2 };
            self.confirmation = Some(Confirmation {
                next,
                choices: f.list,
                row: confirm_row,
                failed: false,
            });
            f.list = ListWindow::new(confirm_row + 1);
            return false;
        };
        if row != confirm.row {
            return false;
        }
        let next = confirm.next;
        let current = &mut self.catalog.assigned[self.role];
        if let Some(save) = &mut self.catalog.save
            && !save(self.role, *current, next)
        {
            confirm.failed = true;
            return false;
        }
        *current = next;
        self.confirmation = None;
        true
    }
}
