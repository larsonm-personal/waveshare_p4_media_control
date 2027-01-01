//! Local preview uses separate list controls. No row is a scene key.
//! The only way to start is to go back to the normal Scenes screen.
use super::*;

const PAGE: usize = 40;

#[derive(Default)]
pub(super) struct Preview {
    selected: Option<usize>,
    page: usize,
    picker: ListWindow,
    previous: ListWindow,
    reset: bool,
}

impl Preview {
    pub(super) fn close(&mut self, f: &mut Face) {
        if f.view == View::ScenePreview {
            f.list = self.previous;
            *self = Self::default();
            f.view = View::Scenes;
            f.choices = Choices::default();
        }
    }

    pub(super) fn press(&mut self, f: &mut Face, key: Key) -> bool {
        if key == Key::PreviewScenes && f.view == View::Scenes && f.has_scene_preview {
            self.previous = f.list;
            f.view = View::ScenePreview;
            self.reset = true;
            return true;
        }
        if f.view != View::ScenePreview {
            return false;
        }
        if matches!(key, Key::Back | Key::PageBack) {
            if self.selected.take().is_some() {
                self.page = 0;
                self.reset = true;
            } else {
                self.close(f);
            }
        } else if let Some(index) = f.selected_row(key) {
            if self.selected.is_none() {
                self.selected = Some(index);
                self.picker = f.list;
            } else if index == 0 && self.page > 0 {
                self.page -= 1;
            } else {
                self.page += 1;
            }
            self.reset = true;
        }
        true
    }

    pub(super) fn render(&mut self, f: &mut Face, scenes: &Scenes, now: u64) {
        if f.view != View::ScenePreview {
            return;
        }
        let targets = &scenes.host.cfg.targets;
        let (title, back, rows) = if let Some(slot) = self.selected {
            let mut rows = scenes.review_rows(slot, now);
            self.page = self.page.min(rows.len().saturating_sub(1) / PAGE);
            let start = self.page * PAGE;
            let more = rows.len() > start + PAGE;
            rows.truncate(start + PAGE);
            if start != 0 {
                rows.drain(..start);
                rows.insert(0, Row::new("Previous steps", "", true));
            }
            if more {
                rows.push(Row::new("More steps", "", true));
            }
            let name = if slot == 0 {
                "All off"
            } else {
                targets.get(slot).map_or("Preview", |t| &t.label)
            };
            // Passive text can change while Back is held. Only a new
            // target or page should retire a contact on that control.
            for row in &mut rows {
                if !row.opens {
                    row.id.push_str("information");
                }
            }
            (name, "Previews", rows)
        } else {
            let rows = targets
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    if i == 0 {
                        Row::new("All off", "Standby and outlets", true)
                    } else {
                        let note = if t.input.is_empty() {
                            "Check the route".to_owned()
                        } else {
                            format!("Receiver | {}", room::public_route(&t.input))
                        };
                        Row::new(&t.label, note, true)
                    }
                })
                .collect();
            ("Preview only", "Scenes", rows)
        };
        if self.reset || f.choices.rows != rows {
            let reset = std::mem::take(&mut self.reset);
            let position = if !reset {
                f.list.position()
            } else if self.selected.is_some() {
                0
            } else {
                self.picker.position()
            };
            f.list = ListWindow::new(rows.len());
            f.list.set(position);
            if reset || f.choices.rows.len() != rows.len() {
                f.list_revision = f.list_revision.wrapping_add(1);
            }
            f.choices = Choices {
                title: title.into(),
                back: back.into(),
                rows,
                cursor: if reset { None } else { f.choices.cursor },
                ..Default::default()
            };
        }
    }
}
