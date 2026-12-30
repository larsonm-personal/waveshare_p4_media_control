//! Public choices contain only a presence bit for learned IR. The product
//! layer validates the private destination, device and command names.
use super::{Failure, Kind, ResultDoc, Value, Writer};
use crate::bindings::{self, Action, Device, TAGS};

mod author;
pub mod packed;
pub use packed::Profile;

/// One decision per original button, including buttons hidden by tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonEdit {
    pub hidden: bool,
    pub overridden: bool,
}

impl Writer<'_> {
    fn remote_fields(&mut self, obj: Value<'_>, fields: &[&str]) -> ResultDoc {
        if obj.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object")));
        }
        if let Some((bad, _)) = obj.members().find(|(k, _)| !fields.contains(k)) {
            return Err(self.invalid(format_args!("Unknown remote field: {bad}")));
        }
        Ok(())
    }
    fn remote_text<'b>(&mut self, obj: Value<'b>, name: &str) -> ResultDoc<&'b str> {
        obj.get(name)
            .and_then(Value::text)
            .filter(|s| bindings::caption(s))
            .ok_or_else(|| self.invalid(format_args!("Invalid remote text: {name}")))
    }
    fn remote_id(&mut self, id: &str) -> ResultDoc {
        if bindings::identifier(id) {
            Ok(())
        } else {
            Err(self.invalid(format_args!("Invalid remote ID: {id}")))
        }
    }
    fn tag_mask(&mut self, list: Option<Value<'_>>) -> ResultDoc<u32> {
        let Some(tags) = list else {
            return Ok(bindings::tag_bit("app_shortcut"));
        };
        if tags.kind() != Kind::Array || tags.count() > TAGS.len() {
            return Err(self.invalid(format_args!("Expected a list of visibility tags")));
        }
        let mut mask = 0;
        for v in tags.elements() {
            let tag = v.text().unwrap_or("");
            let bit = bindings::tag_bit(tag);
            if bit == 0 {
                return Err(self.invalid(format_args!("Unknown visibility tag: {tag}")));
            }
            if mask & bit != 0 {
                return Err(self.invalid(format_args!("Duplicate visibility tag: {tag}")));
            }
            mask |= bit;
        }
        Ok(mask)
    }
    fn override_key(&mut self, b: Value<'_>, family: Device, id: &str) -> ResultDoc {
        self.remote_fields(b, &["action", "unavailable"])?;
        self.remote_id(id)?;
        self.assignment(b, family, id).map(|_| ())
    }
    fn assignment<'b>(
        &mut self,
        b: Value<'b>,
        family: Device,
        id: &str,
    ) -> ResultDoc<(Action, &'b str)> {
        if b.get("action").is_some() == b.get("unavailable").is_some() {
            return Err(self.invalid(format_args!(
                "Choose one action or unavailable reason for {id}"
            )));
        }
        let Some(action) = b.get("action") else {
            return Ok((Action::Unavailable, self.remote_text(b, "unavailable")?));
        };
        let (kind, field, why) = match self.remote_text(action, "action")? {
            "remote.key" => (Action::Key, "key", "Unknown remote key"),
            "receiver.volume" => (Action::ReceiverVolume, "key", "Unknown receiver volume key"),
            "receiver.compression" => (
                Action::ReceiverCompression,
                "value",
                "Unknown receiver compression level",
            ),
            "receiver.input" => (Action::ReceiverInput, "value", "Unknown receiver input"),
            "tv.input" => (Action::TvInput, "value", "Expected a TV input ID"),
            "remote.ir" => {
                self.remote_fields(action, &["action"])?;
                return Ok((Action::Infrared, ""));
            }
            _ => return Err(self.invalid(format_args!("Unknown remote action for {id}"))),
        };
        self.remote_fields(action, &["action", field])?;
        let value = self.remote_text(action, field)?;
        if !bindings::valid_action(family, kind, value) {
            return Err(self.invalid(format_args!("{why} for {id}")));
        }
        Ok((kind, value))
    }
    fn apply_catalog(
        &mut self,
        map: &Profile,
        hidden: u32,
        overrides: Option<Value<'_>>,
    ) -> ResultDoc<Vec<ButtonEdit>> {
        let mut edits = Vec::with_capacity(map.buttons.len());
        for button in &map.buttons {
            edits.push(ButtonEdit {
                hidden: button.tags & hidden != 0,
                overridden: overrides.is_some_and(|changes| changes.get(&button.id).is_some()),
            });
        }
        if let Some(changes) = overrides {
            for (id, _) in changes.members() {
                if !map.buttons.iter().any(|button| button.id == id) {
                    return Err(self.invalid(format_args!("Unknown button {id} on {}", map.id)));
                }
            }
        }
        if edits.iter().all(|e| e.hidden) {
            return Err(self.invalid(format_args!("Keep at least one button visible")));
        }
        Ok(edits)
    }

    /// A room document can validate several choices without a map.
    /// When binding a single profile we also resolve every button edit.
    pub fn profile(
        &mut self,
        choices: Value<'_>,
        catalog: Option<&Profile>,
    ) -> ResultDoc<Vec<ButtonEdit>> {
        self.used = 0;
        self.remote_fields(choices, &super::assets::ROLES)?;
        if catalog.is_some() && choices.count() != 1 {
            return Err(self.invalid(format_args!("Expected one selected handset")));
        }
        for (role, choice) in choices.members() {
            self.remote_fields(
                choice,
                &[
                    "profile",
                    "revision",
                    "mode",
                    "ir",
                    "overrides",
                    "hide_tags",
                ],
            )?;
            let hidden = self.tag_mask(choice.get("hide_tags"))?;
            let id = self.remote_text(choice, "profile")?;
            self.remote_id(id)?;
            let Some(revision) = choice
                .get("revision")
                .and_then(Value::integer)
                .filter(|v| (1..=65535).contains(v))
            else {
                return Err(self.invalid(format_args!(
                    "Invalid remote dimension, coordinate or version"
                )));
            };
            let mode = choice.get("mode").map_or(Some("ip_only"), Value::text);
            if !matches!(mode, Some("ip_only" | "ir_only" | "ip_first")) {
                return Err(self.invalid(format_args!("Unknown remote mode")));
            }
            match choice.get("ir").map(|v| v.kind()) {
                None if mode == Some("ip_only") => {}
                Some(Kind::True) => {}
                _ => return Err(self.invalid(format_args!("Select an IR destination"))),
            }
            let family = Device::from_role(role)
                .ok_or_else(|| self.invalid(format_args!("Unknown device: {role}")))?;
            let changes = choice.get("overrides");
            if let Some(values) = changes {
                if values.kind() != Kind::Object || values.count() > 128 {
                    return Err(self.invalid(format_args!("Expected button overrides")));
                }
                for (key, binding) in values.members() {
                    self.override_key(binding, family, key)?;
                }
            }
            if let Some(map) = catalog {
                if !bindings::selected(
                    family,
                    map.device.role(),
                    &map.id,
                    map.revision,
                    id,
                    revision as u32,
                ) {
                    return Err(self.invalid(format_args!("Wrong handset or revision for {role}")));
                }
                return self.apply_catalog(map, hidden, changes);
            }
        }
        Ok(Vec::new())
    }
}
