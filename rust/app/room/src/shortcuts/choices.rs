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
        for item in items {
            let rows = &mut list.rows;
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
                        rows.push(Row::new(chord(key), catalog.describe(config, &bind), true));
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
                        let note = chord(key);
                        for label in catalog.labels() {
                            rows.push(Row::new(label, &note, true));
                        }
                    }
                }
                Actions => catalog.show_actions(config, group, &mut list),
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
                        rows.push(Row::new("New", catalog.describe(config, &bind), true));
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
