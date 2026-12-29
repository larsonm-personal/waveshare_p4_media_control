//! One pass over the page actions. The result is a kind and, where
//! applicable, a verified slot in a catalog owned by the caller.
use super::{Failure, Kind, ResultDoc, Value, Writer, content::ROLES};
use crate::{bindings::identifier, pages::Key};
include!(concat!(env!("OUT_DIR"), "/actions.rs"));

type Binding = (u32, u32);
fn text<'a>(obj: Value<'a>, k: &str) -> Option<&'a str> {
    obj.get(k)?.text()
}
fn named(set: &[(&str, Key)], s: Option<&str>) -> Option<Key> {
    set.iter()
        .find(|(word, _)| Some(*word) == s)
        .map(|item| item.1)
}

impl Writer<'_> {
    fn role_slot(&mut self, v: Value<'_>, path: &str) -> ResultDoc<usize> {
        ROLES
            .iter()
            .position(|s| Some(*s) == text(v, "role"))
            .ok_or_else(|| self.invalid(format_args!("Expected a handset role at {path}.role")))
    }
    fn action_key(&mut self, v: Value<'_>, path: &str) -> ResultDoc<Key> {
        if let Some(key) = named(WORDS, v.text()) {
            return Ok(key);
        }
        match text(v, "action") {
            Some("handset.open") if v.count() == 2 => return Ok(HANDSETS[self.role_slot(v, path)?]),
            Some("page.open") => {
                if v.count() == 2
                    && let Some(k) = named(DEST, text(v, "page"))
                {
                    return Ok(k);
                }
                return Err(self.invalid(format_args!("Expected a known page ID at {path}.page")));
            }
            Some(name) if v.count() == 1 => {
                if let Some(k) = named(COMMANDS, Some(name)) {
                    return Ok(k);
                }
            }
            _ => {}
        }
        Err(self.invalid(format_args!("Unknown button action at {path}")))
    }
    fn scene_link(&mut self, ids: Value<'_>, v: Value<'_>, path: &str) -> ResultDoc<Binding> {
        if text(v, "action") != Some("scene.select") {
            return Err(self.invalid(format_args!("Expected scene.select at {path}.action")));
        }
        let Some(id) = text(v, "scene").filter(|_| v.count() == 2) else {
            return Err(self.invalid(format_args!("Expected a scene ID at {path}.scene")));
        };
        let pos = ids
            .elements()
            .position(|s| s.text() == Some(id))
            .ok_or_else(|| self.invalid(format_args!("Unknown scene ID at {path}.scene")))?;
        Ok((BIND_SCENE, pos as u32))
    }
    fn equipment_action(&mut self, v: Value<'_>, path: &str) -> ResultDoc<Binding> {
        let ha = text(v, "device") == Some("home_assistant");
        let field = if ha { "target" } else { "choose" };
        for (name, _) in v.members() {
            if !matches!(name, "device" | "action" | "value" | "label") && name != field {
                return Err(self.invalid(format_args!("Unexpected field at {path}.{name}")));
            }
        }
        if !ha && text(v, "device") != Some("denon") {
            return Err(self.invalid(format_args!("Unknown equipment role at {path}.device")));
        }
        let action = text(v, "action");
        let activate = ha && action == Some("activate_scene");
        if !activate && action != Some(if ha { "switch" } else { "compression" }) {
            return Err(self.invalid(format_args!("Unknown equipment action at {path}.action")));
        }
        if let Some(label) = v.get("label")
            && !label.text().is_some_and(|s| {
                s.len() <= 16
                    && !s.trim_matches(' ').is_empty()
                    && s.bytes().all(|b| (32..=126).contains(&b))
            })
        {
            return Err(self.invalid(format_args!(
                "Expected a short button label at {path}.label"
            )));
        }
        if ha {
            if !text(v, "target").is_some_and(|s| identifier(s) && !s.starts_with('-')) {
                return Err(self.invalid(format_args!("Expected a public role at {path}.target")));
            }
            if activate {
                if v.get("value").is_some() {
                    return Err(self.invalid(format_args!(
                        "Lighting scenes take no value at {path}.value"
                    )));
                }
                return Ok((BIND_LIGHT, 0));
            }
            match text(v, "value") {
                Some("on") => Ok((BIND_SWITCH, 1)),
                Some("off") => Ok((BIND_SWITCH, 0)),
                _ => Err(self.invalid(format_args!("Expected on or off at {path}.value"))),
            }
        } else if let Some(choose) = v.get("choose") {
            if choose.kind() != Kind::True || v.get("value").is_some() {
                return Err(self.invalid(format_args!(
                    "Set true without a fixed value at {path}.choose"
                )));
            }
            Ok((BIND_CHOOSE, 0))
        } else {
            LEVELS
                .iter()
                .position(|s| Some(*s) == text(v, "value"))
                .map(|i| (BIND_COMPRESS, i as u32))
                .ok_or_else(|| {
                    self.invalid(format_args!("Invalid compression level at {path}.value"))
                })
        }
    }
    fn resolve_action(
        &mut self,
        ids: Value<'_>,
        site: u32,
        path: &str,
        v: Value<'_>,
    ) -> ResultDoc<Binding> {
        if site == SITE_SCENE && v.kind() == Kind::Object {
            return self.scene_link(ids, v, path);
        }
        if matches!(site, SITE_SIMPLE | SITE_SCENE) {
            return Ok((BIND_KEY, self.action_key(v, path)? as u32));
        }
        if !matches!(site, SITE_SHORTCUT | SITE_RING | SITE_FAVORITE) {
            return Err(self.invalid(format_args!("Unknown action site")));
        }
        if text(v, "action") == Some("handset.press") {
            let role = self.role_slot(v, path)?;
            let Some(id) = text(v, "button").filter(|_| v.count() == 3) else {
                return Err(self.invalid(format_args!(
                    "Expected just a handset role and button at {path}"
                )));
            };
            if !identifier(id) {
                return Err(self.invalid(format_args!("Invalid button ID at {path}.button")));
            }
            return Ok((BIND_HANDSET, role as u32));
        }
        if v.get("device").is_some() {
            return self.equipment_action(v, path);
        }
        if text(v, "action") == Some("scene.select") {
            return self.scene_link(ids, v, path);
        }
        let key = self.action_key(v, path)?;
        let extra =
            matches!(key, Key::PageBack | Key::Home | Key::FullRemote) || HANDSETS.contains(&key);
        if !HOME.contains(&key) && !(site == SITE_SHORTCUT && extra) {
            return Err(self.invalid(format_args!("Action not available at {path}")));
        }
        if site == SITE_FAVORITE && key == Key::Favorites {
            return Err(self.invalid(format_args!("Favorites cannot open itself at {path}")));
        }
        if site == SITE_SHORTCUT && key == Key::None {
            return Err(self.invalid(format_args!(
                "Use a Home action or public catalog reference at {path}"
            )));
        }
        Ok((BIND_KEY, key as u32))
    }
    pub(super) fn actions(&mut self, doc: Value<'_>) -> ResultDoc {
        self.fields(doc, &["ids", "actions"])?;
        let (Some(ids), Some(entries)) = (doc.get("ids"), doc.get("actions")) else {
            return Err(self.invalid(format_args!("Missing action list")));
        };
        if ids.kind() != Kind::Array || ids.count() > 4 || entries.kind() != Kind::Array {
            return Err(self.invalid(format_args!("Invalid action list")));
        }
        if self.buf.len() < entries.count() * 8 {
            return Err(Failure::Capacity);
        }
        for entry in entries.elements() {
            let mut args = entry.elements();
            let (Some(site), Some(path), Some(value), None) = (
                args.next()
                    .and_then(Value::integer)
                    .and_then(|n| u32::try_from(n).ok()),
                args.next().and_then(Value::text),
                args.next(),
                args.next(),
            ) else {
                return Err(self.invalid(format_args!("Invalid action row")));
            };
            let (kind, operand) = self.resolve_action(ids, site, path, value)?;
            for word in [kind, operand] {
                self.buf[self.used..self.used + 4].copy_from_slice(&word.to_ne_bytes());
                self.used += 4;
            }
        }
        Ok(())
    }
}
