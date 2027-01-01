//! Catalog browsing, decoded button filters and profile previews. These
//! menus borrow the current match. They never submit an answer.
use super::{Action, Picker, Row, ffi};
use std::collections::{BTreeMap, BTreeSet};

fn label(n: usize, kind: &str) -> String {
    format!("{n} {kind}{}", if n == 1 { "" } else { "s" })
}
fn model(name: String) -> String {
    // Some catalogs join the identical Flipper folder and file names.
    let middle = name.len() / 2;
    if middle > 0 && name.as_bytes()[middle] == b' ' && name[..middle] == name[middle + 1..] {
        return name[..middle].to_owned();
    }
    name
}

impl Picker {
    pub(super) fn brands(&mut self, initial: Option<char>) {
        // Copy each distinct display name just once, even for large indexes.
        let brands = self.db.brands();
        if initial.is_none() && brands.len() > 24 {
            self.page("Brand initials");
            let mut letters = BTreeMap::new();
            for name in brands.keys() {
                *letters
                    .entry(name.chars().next().unwrap_or('?'))
                    .or_default() += 1usize;
            }
            for (ch, count) in letters {
                self.rows.push(Row::new(
                    ch.to_string(),
                    label(count, "brand"),
                    Action::Initial(ch),
                ));
            }
        } else {
            self.page("Which brand?");
            for (name, id) in brands {
                if initial.is_none() || initial == Some(name.chars().next().unwrap_or('?')) {
                    self.rows
                        .push(Row::new(name, "Browse candidates", Action::StartBrand(id)));
                }
            }
        }
    }

    fn has_raw(&self) -> bool {
        self.db
            .candidates()
            .iter()
            .any(|&id| self.db.engine.raw_only(id))
    }
    pub(super) fn count(&self) -> String {
        let profiles = label(self.db.candidates().len(), "profile");
        if self.has_raw() {
            profiles
        } else {
            format!(
                "{profiles}  /  {}",
                label(self.db.engine.set_count(), "set")
            )
        }
    }

    pub(super) fn buttons(&mut self) {
        let list = self.db.filter(&self.wanted);
        self.page(if self.wanted.is_empty() {
            "Which button?"
        } else {
            "Second button"
        });
        for (button, n) in list.choices {
            let note = format!("Listed in {n} of {} sets", list.sets.len());
            self.rows.push(Row::new(
                ffi::button_name(button),
                note,
                Action::Filter(button),
            ));
        }
    }
    pub(super) fn shortlist(&mut self) {
        let list = self.db.filter(&self.wanted);
        if self.wanted.is_empty() {
            let raw = self.has_raw();
            self.page(if !raw && self.db.engine.done() {
                "Possible match"
            } else {
                "Candidates"
            });
            let note = if self.db.engine.fuzzy() {
                "Raw timing similarity"
            } else {
                "Unverified  /  No IR sent"
            };
            self.rows.push(Row::new(self.count(), note, Action::Info));
            if !list.choices.is_empty() {
                self.rows.push(Row::new(
                    "Filter by button",
                    if raw {
                        "Excludes raw-only profiles"
                    } else {
                        "Choose up to two listed keys"
                    },
                    Action::Buttons,
                ));
            }
        } else {
            self.page("Filtered sets");
            let keys = self
                .wanted
                .iter()
                .copied()
                .map(ffi::button_name)
                .collect::<Vec<_>>()
                .join(" and ");
            self.rows.push(Row::new(
                keys,
                format!("{} of {} sets  /  Unverified", list.sets.len(), list.total),
                Action::Info,
            ));
            if self.wanted.len() == 1 && !list.choices.is_empty() {
                self.rows.push(Row::new(
                    "Add a button",
                    "Require both keys",
                    Action::Buttons,
                ));
            }
        }
        let e = &self.db.engine;
        for id in list.sets {
            self.rows.push(Row::new(
                model(e.model(id)),
                format!("{}  /  {}", e.label(id), e.category(id)),
                Action::Inspect(id),
            ));
        }
        if self.wanted.is_empty() {
            for &id in self.db.candidates() {
                if e.raw_only(id) {
                    self.rows.push(Row::new(
                        model(e.model(id)),
                        format!("{}  /  Raw Power only", e.label(id)),
                        Action::Inspect(id),
                    ));
                }
            }
        } else {
            self.rows.push(Row::new(
                "Clear filters",
                "Keep all previous answers",
                Action::ClearFilters,
            ));
        }
        self.rows
            .push(Row::new("Start again", "Clear answers", Action::Restart));
    }
    pub(super) fn inspect(&mut self, id: u32) {
        self.page("Profile preview");
        let e = &self.db.engine;
        self.rows.push(Row::new(
            model(e.model(id)),
            format!("{}  /  {}", e.label(id), e.category(id)),
            Action::Info,
        ));
        self.rows.push(Row::new(
            "Candidate only",
            "No assignment or transmission",
            Action::Info,
        ));
        let mut keys = BTreeSet::from_iter(e.keys(id));
        if keys.is_empty() {
            self.rows.push(Row::new(
                "Raw Power only",
                "Compare another learned key",
                Action::Info,
            ));
            return;
        }
        // Keep the model, warning and up to two requested buttons on
        // the first dial page. Only show keys actually in this profile.
        for key in &self.wanted {
            if keys.remove(key) {
                self.rows.push(Row::new(
                    ffi::button_name(*key),
                    "Indexed button",
                    Action::Info,
                ));
            }
        }
        let set = e.set(id);
        for &other in self.db.candidates() {
            if id != other && set == e.set(other) {
                self.rows.push(Row::new(
                    model(e.model(other)),
                    format!("Same set  /  {}", e.label(other)),
                    Action::Info,
                ));
            }
        }
        for key in keys {
            self.rows.push(Row::new(
                ffi::button_name(key),
                "Indexed button",
                Action::Info,
            ));
        }
    }
}
