//! Project the editor state to the same rows for keyboard, Webmin and touch.
use super::*;

impl Shortcuts {
    pub(super) fn choices(&self, config: &Config) -> Choices {
        let Some(catalog) = self.catalog.as_deref() else {
            return Choices::default();
        };
        let stage = self.editor.stage();
        let group = self.editor.group();
        let trigger = self.editor.trigger();
        let (name, back, items) = layout(stage, true);
        let mut list = Choices {
            title: name.into(),
            back: back.into(),
            ..Default::default()
        };
        let rows = &mut list.rows;
        for item in items {
            use Part::*;
            match item.1 {
                Fixed(label, note) => rows.push(Row::new(label, note, true)),
                Saved | Guide => {
                    for s in self.bindings.iter() {
                        if matches!(item.1, Saved) || s.trigger.modifiers.ctrl() {
                            rows.push(Row::new(
                                chord(s.trigger),
                                catalog.describe(config, &s.bind),
                                true,
                            ));
                        }
                    }
                    if rows.is_empty() {
                        rows.push(Row::new("No Ctrl shortcuts", "Add one in Settings", true));
                    }
                }
                Current => {
                    if let (Some(key), Some(bind)) = (trigger, self.draft_binding()) {
                        rows.push(Row::new(chord(key), catalog.describe(config, bind), true));
                    }
                }
                Modifiers => {
                    for modifiers in KeyModifiers::ALL {
                        rows.push(Row::new(modifiers.label(), "", true));
                    }
                }
                Groups => {
                    for &(label, _, _) in KEY_GROUPS {
                        rows.push(Row::new(label, "", true));
                    }
                }
                Keys => {
                    let (_, first, last) = KEY_GROUPS[group];
                    for k in first..=last {
                        if let Some(name) = key_name(k) {
                            rows.push(Row::new(title(name), "", true));
                        }
                    }
                }
                Devices => {
                    if let Some(key) = trigger {
                        for (label, _) in &catalog.actions {
                            rows.push(Row::new(label, chord(key), true));
                        }
                    }
                }
                Actions => {
                    let (label, buttons) = &catalog.actions[group];
                    list.title = label.clone();
                    for button in buttons {
                        if let Button::Handset { role, button } = button {
                            let choice = catalog.choice(role, button);
                            rows.push(Row::new(
                                choice.map_or(button.as_str(), |c| &c.label),
                                choice.map_or("Unavailable", |c| &c.assignment),
                                true,
                            ));
                        } else {
                            let id = if let Button::Scene { id, .. } = button {
                                id.as_str()
                            } else {
                                ""
                            };
                            rows.push(Row::new(catalog.describe(config, button), id, true));
                        }
                    }
                }
                Existing => {
                    if let Some(i) = self.editor.duplicate() {
                        rows.push(Row::new(
                            "Current",
                            catalog.describe(config, &self.bindings[i].bind),
                            true,
                        ));
                    }
                }
                Proposed => {
                    if let Some(bind) = self.draft_binding() {
                        rows.push(Row::new("New", catalog.describe(config, bind), true));
                    }
                }
                Replace => {
                    if let Some(key) = trigger {
                        rows.push(Row::new("Replace", chord(key), true));
                    }
                }
            }
        }
        list
    }
}
