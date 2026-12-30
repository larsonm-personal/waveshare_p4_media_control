use super::{
    Kind, ResultDoc, Value, Writer,
    actions::{Binding, Catalog, Site},
};

use crate::shortcuts::{Modifiers, Shortcut, Trigger};

impl Writer<'_> {
    fn trigger<'a>(&mut self, item: Value<'a>, i: usize) -> ResultDoc<(Trigger, Value<'a>)> {
        let (Some(key), Some(mods), Some(bind)) =
            (item.get("key"), item.get("mods"), item.get("bind"))
        else {
            return Err(self.invalid(format_args!(
                "Expected mods, key and bind at pages.shortcuts[{i}]"
            )));
        };
        if item.count() != 3 {
            return Err(self.invalid(format_args!(
                "Expected mods, key and bind at pages.shortcuts[{i}]"
            )));
        }
        let key = key.text().ok_or_else(|| {
            self.invalid(format_args!(
                "Expected a key name at pages.shortcuts[{i}].key"
            ))
        })?;
        if mods.kind() != Kind::Array {
            return Err(self.invalid(format_args!(
                "Expected a modifier list at pages.shortcuts[{i}].mods"
            )));
        }
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        for name in mods.elements() {
            let name = name.text().ok_or_else(|| {
                self.invalid(format_args!(
                    "Expected a key name at pages.shortcuts[{i}].mods"
                ))
            })?;
            if !ctrl && name.eq_ignore_ascii_case("ctrl") {
                ctrl = true;
            } else if !alt && name.eq_ignore_ascii_case("alt") {
                alt = true;
            } else if !shift && name.eq_ignore_ascii_case("shift") {
                shift = true;
            } else {
                return Err(self.invalid(format_args!(
                    "Unknown or repeated modifier at pages.shortcuts[{i}].mods"
                )));
            }
        }
        if ctrl == alt {
            return Err(self.invalid(format_args!(
                "Use either Ctrl or Alt with optional Shift at pages.shortcuts[{i}].mods"
            )));
        }
        let modifiers = Modifiers::from_keys(ctrl, shift);
        let trigger = Trigger::named(key, modifiers).ok_or_else(|| {
            self.invalid(format_args!(
                "Unknown keyboard key at pages.shortcuts[{i}].key"
            ))
        })?;
        Ok((trigger, bind))
    }

    pub fn shortcuts(
        &mut self,
        items: Value<'_>,
        catalog: Catalog<'_>,
    ) -> ResultDoc<Vec<Shortcut<Binding>>> {
        self.used = 0;
        if items.kind() != Kind::Array {
            return Err(self.invalid(format_args!("Expected an array at pages.shortcuts")));
        }
        let mut shortcuts = Vec::<Shortcut<Binding>>::new();
        for (i, item) in items.elements().enumerate() {
            let (key, value) = self.trigger(item, i)?;
            if let Some(first) = shortcuts.iter().position(|other| other.trigger == key) {
                return Err(self.invalid(format_args!(
                    "Duplicate shortcut at pages.shortcuts[{first}] and pages.shortcuts[{i}]"
                )));
            }
            if value.text() == Some("none")
                || value
                    .get("ir")
                    .and_then(|ir| ir.get("timings_us"))
                    .is_some()
            {
                return Err(self.invalid(format_args!(
                    "Use a Home action or public catalog reference at pages.shortcuts[{i}].bind"
                )));
            }
            let binding = self.resolve_action(
                catalog,
                Site::Shortcut,
                format_args!("pages.shortcuts[{i}].bind"),
                value,
            )?;
            shortcuts.push(Shortcut {
                trigger: key,
                bind: binding,
            });
        }
        Ok(shortcuts)
    }
}
