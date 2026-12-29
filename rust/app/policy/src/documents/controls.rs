//! Validate resolved controls together, in the order of the generated
//! adapter. No private IR waveforms, device handles or native addresses.
use super::{Kind, MENUS, ResultDoc, Value, Writer};
use crate::pages::Key;
use core::fmt::{self, Write};

struct Control {
    page: &'static str,
    name: &'static str,
    choices: &'static [Key],
    ring: bool,
    index: usize,
}
include!(concat!(env!("OUT_DIR"), "/controls.rs"));

pub(super) fn key(value: Value<'_>) -> Option<Key> {
    let n = i32::try_from(value.integer()?).ok()?;
    let item = Key::read(n);
    (item as i32 == n).then_some(item)
}

impl Control {
    fn accepts(&self, action: Key) -> bool {
        if self.choices.contains(&action) {
            return true;
        }
        self.ring
            && (matches!(
                action,
                Key::Scene1 | Key::Scene2 | Key::Scene3 | Key::Scene4
            ) || action as usize == Key::IrTop as usize + self.index
                || action as usize == Key::EquipmentTop as usize + self.index)
    }
}

fn choices(writer: &mut Writer<'_>, keys: &[Key]) -> fmt::Result {
    writer.write_char('[')?;
    for (i, k) in keys.iter().enumerate() {
        if i != 0 {
            writer.write_char(',')?;
        }
        write!(writer, "{}", *k as u32)?;
    }
    writer.write_char(']')
}

impl Writer<'_> {
    pub(super) fn page_editor(&mut self) -> ResultDoc {
        self.write_str(r#"{"keys":["#)?;
        for (i, field) in FIELDS.iter().enumerate() {
            if i != 0 {
                self.write_char(',')?;
            }
            choices(self, field.choices)?;
        }
        self.write_str(r#"],"rows":"#)?;
        choices(self, ROWS)?;
        self.write_str(r#","sections":"#)?;
        choices(self, SECTIONS)?;
        self.write_str(r#","keyboard":["follow player","off"],"menus":{"source":["#)?;
        for (i, source) in MENUS.iter().enumerate() {
            if i != 0 {
                self.write_char(',')?;
            }
            bounded_json::quoted(self, source)?;
        }
        self.write_str(r#"],"row":["menu.select","none"],"back":["menu.back","menu.close"]}}"#)?;
        Ok(())
    }
    fn order(&mut self, doc: Value<'_>, name: &str, allowed: &[Key]) -> ResultDoc {
        let Some(list) = doc.get(name) else {
            return Ok(());
        };
        if list.kind() != Kind::Array || !(1..=allowed.len()).contains(&list.count()) {
            let max = allowed.len();
            return Err(self.invalid(format_args!(
                "Expected one to {max} entries at pages.settings.{name}"
            )));
        }
        for (pos, value) in list.elements().enumerate() {
            let action = key(value);
            if !action.is_some_and(|k| allowed.contains(&k))
                || list.elements().take(pos).any(|v| key(v) == action)
            {
                return Err(self.invalid(format_args!(
                    "Invalid or repeated setting at pages.settings.{name}[{pos}]"
                )));
            }
        }
        Ok(())
    }
    fn menus(&mut self, doc: Value<'_>) -> ResultDoc {
        let Some(rows) = doc.get("menus").filter(|v| v.kind() == Kind::Array) else {
            return Err(self.invalid(format_args!("Expected a list at pages.menus")));
        };
        let mut seen = 0u32;
        self.write_str(r#"{"menus":["#)?;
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
            if let Some(list) = row.get("list") {
                self.list_labels(list, format_args!("pages.menus[{i}]"))?;
            }
            let source = row.get("source").and_then(Value::text);
            let slot = MENUS
                .iter()
                .position(|k| Some(*k) == source)
                .filter(|s| seen & (1 << s) == 0)
                .ok_or_else(|| {
                    self.invalid(format_args!(
                        "Unknown or repeated menu at pages.menus[{i}].source"
                    ))
                })?;
            seen |= 1 << slot;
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
            if i > 0 {
                self.write_char(',')?;
            }
            write!(self, "[{slot},{select},{}]", back as u32)?;
        }
        let follow = match doc.get("keyboard") {
            None => true,
            Some(v) => match v.text() {
                Some("follow player") => true,
                Some("off") => false,
                _ => {
                    return Err(self.invalid(format_args!(
                        "Expected follow player or off at pages.keypad.keyboard"
                    )));
                }
            },
        };
        write!(self, "],\"follow\":{follow}}}")?;
        Ok(())
    }

    pub(super) fn controls(&mut self, doc: Value<'_>) -> ResultDoc {
        self.fields(
            doc,
            &["keys", "menus", "keyboard", "rows", "sections", "overrides"],
        )?;
        let Some(list) = doc
            .get("keys")
            .filter(|v| v.kind() == Kind::Array && v.count() == FIELDS.len())
        else {
            return Err(self.invalid(format_args!("Missing page controls.")));
        };
        let mut resolved = [Key::None; FIELDS.len()];
        for (i, (field, value)) in FIELDS.iter().zip(list.elements()).enumerate() {
            let Some(k) = key(value).filter(|k| field.accepts(*k)) else {
                return Err(self.invalid(format_args!(
                    "Action not available at pages.{}.{}",
                    field.page, field.name
                )));
            };
            resolved[i] = k;
        }
        if let Some(extras) = doc.get("overrides") {
            if extras.kind() != Kind::Object {
                return Err(self.invalid(format_args!("Expected Home overrides.")));
            }
            for (id, values) in extras.members() {
                for (slot, raw) in values.members() {
                    let ok = FIELDS.iter().any(|s| {
                        s.page == "home"
                            && !s.ring
                            && s.name == slot
                            && key(raw).is_some_and(|k| s.accepts(k))
                    });
                    if !ok {
                        return Err(self.invalid(format_args!(
                            "Action not available at pages.home.by_scene.{id}.{slot}"
                        )));
                    }
                }
            }
        }
        if resolved.iter().filter(|k| **k == Key::ScreenOff).count() != 1 {
            return Err(self.invalid(format_args!("Keep one screen off button on pages.receiver")));
        }
        for (i, field) in FIELDS.iter().enumerate() {
            let k = resolved[i];
            if k == Key::None {
                continue;
            }
            let Some(prior) = FIELDS[..i].iter().enumerate().find_map(|(j, prev)| {
                (prev.page == field.page && resolved[j] == k).then_some(prev.name)
            }) else {
                continue;
            };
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
        self.order(doc, "rows", ROWS)?;
        self.order(doc, "sections", SECTIONS)?;
        self.menus(doc)
    }
}
