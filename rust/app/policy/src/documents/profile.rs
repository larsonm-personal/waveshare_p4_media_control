//! Public choices contain only a presence bit for learned IR. The native
//! owner validates the private destination, device and command names.
use super::{Failure, Kind, ResultDoc, Value, Writer};
use crate::bindings::{self, Action, Device, TAGS};

/// A validated source map. Keys stay in source order, before filtering.
pub trait Catalog {
    fn role(&self) -> &str;
    fn family(&self) -> &str;
    fn id(&self) -> &str;
    fn revision(&self) -> u32;
    fn count(&self) -> usize;
    fn button(&self, slot: usize) -> Option<(&str, u32)>;
}

pub const HIDDEN: u8 = 1;
pub const OVERRIDDEN: u8 = 2;

fn device(name: &str) -> Option<Device> {
    [Device::Receiver, Device::Tv, Device::Disc, Device::Shield]
        .into_iter()
        .find(|d| d.role() == name)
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
        if b.count() != 1 {
            return Err(self.invalid(format_args!(
                "Choose one action or unavailable reason for {id}"
            )));
        }
        let Some(action) = b.get("action") else {
            self.remote_text(b, "unavailable")?;
            return Ok(());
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
            "remote.ir" => return self.remote_fields(action, &["action"]),
            _ => return Err(self.invalid(format_args!("Unknown remote action for {id}"))),
        };
        self.remote_fields(action, &["action", field])?;
        let value = self.remote_text(action, field)?;
        if !bindings::valid_action(family, kind, value) {
            return Err(self.invalid(format_args!("{why} for {id}")));
        }
        Ok(())
    }
    fn apply_catalog(
        &mut self,
        map: &dyn Catalog,
        hidden: u32,
        overrides: Option<Value<'_>>,
    ) -> ResultDoc {
        let count = map.count();
        if !(1..=128).contains(&count) {
            return Err(self.invalid(format_args!("Expected 1 to 128 remote buttons")));
        }
        if count > self.buf.len() {
            return Err(Failure::Capacity);
        }
        let mut visible = 0;
        for i in 0..count {
            let Some((id, tags)) = map
                .button(i)
                .filter(|(id, tags)| bindings::identifier(id) && tags >> TAGS.len() == 0)
            else {
                return Err(self.invalid(format_args!("Invalid source key")));
            };
            if (0..i).any(|j| map.button(j).is_some_and(|row| row.0 == id)) {
                return Err(self.invalid(format_args!("Duplicate button: {id}")));
            }
            let mut flags = 0;
            if tags & hidden != 0 {
                flags |= HIDDEN
            } else {
                visible += 1
            }
            if overrides.and_then(|o| o.get(id)).is_some() {
                flags |= OVERRIDDEN
            }
            self.buf[i] = flags;
        }
        if let Some(changes) = overrides {
            for (id, _) in changes.members() {
                if !(0..count).any(|i| map.button(i).is_some_and(|row| row.0 == id)) {
                    return Err(self.invalid(format_args!("Unknown button {id} on {}", map.id())));
                }
            }
        }
        if visible == 0 {
            return Err(self.invalid(format_args!("Keep at least one button visible")));
        }
        self.used = count;
        Ok(())
    }
    pub fn profile(&mut self, choices: Value<'_>, catalog: Option<&dyn Catalog>) -> ResultDoc {
        self.used = 0;
        self.remote_fields(choices, super::content::ROLES)?;
        if let Some(map) = catalog
            && (choices.count() != 1 || choices.get(map.role()).is_none())
        {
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
            let family =
                device(role).ok_or_else(|| self.invalid(format_args!("Unknown device: {role}")))?;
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
                    map.family(),
                    map.id(),
                    map.revision(),
                    id,
                    revision as u32,
                ) {
                    return Err(self.invalid(format_args!("Wrong handset or revision for {role}")));
                }
                self.apply_catalog(map, hidden, changes)?;
            }
        }
        Ok(())
    }
}
