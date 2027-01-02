//! The installer works on disposable source documents and never copies
//! named IR assignments into the profile stored alongside the artwork.
use super::{settings::choices, validation::validate};
use crate::prelude::*;
pub use puck_dial::regions::{Bounds, Point};
pub use puck_policy::{
    bindings::{Action, Device},
    documents::profile::packed::{Button, Image, Profile},
};
use puck_policy::{
    bindings::{
        api_only_id,
        catalog::{explicit_ir_only, permits_ir},
    },
    documents::{
        Writer,
        profile::packed::{self, Format},
    },
};

pub fn parse(doc: &Json) -> Result<Profile> {
    unpack(doc.to_string().as_bytes(), Format::Source)
}

pub fn installed(raw: &[u8]) -> Result<Profile> {
    unpack(raw, Format::Installed)
}

fn unpack(raw: &[u8], format: Format) -> Result<Profile> {
    if raw.len() > packed::MAX_BYTES {
        return Err("Remote document too large".into());
    }
    let mut error = [0; 320];
    let mut writer = Writer::new(&mut error);
    let result = packed::unpack(format, &mut writer, raw);
    validate(&writer, result)
}

fn project(profile: &Profile, doc: &mut Json, preview: bool) -> Result<()> {
    for (button, key) in doc["buttons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(&profile.buttons)
    {
        if button.contains("ip") {
            button["action"] = match key.action {
                Action::Key => json!({ "action": "remote.key", "key": key.value }),
                Action::ReceiverInput => json!({ "action": "receiver.input", "value": key.value }),
                _ => return Err("Invalid resolved command".into()),
            };
        }
        if !preview {
            let fields = button.as_object_mut().unwrap();
            fields.remove("ip");
            fields.remove("ir");
        } else {
            if api_only_id(profile.device, &key.id) {
                button.set("ir_protected", true);
            } else if explicit_ir_only(profile.device, &key.id) {
                button.set("ir_explicit_only", true);
            }
            if button.contains("ir") {
                button.set(
                    "ir_allowed",
                    permits_ir(profile.device, key.action, &key.id, &key.value),
                );
            }
        }
    }
    if !preview {
        let fields = doc.as_object_mut().unwrap();
        fields.remove("ip");
        fields.remove("ir");
    }
    Ok(())
}
pub fn strip_tags(doc: &mut Json) {
    if let Some(list) = doc["buttons"].as_array_mut() {
        for key in list {
            if let Some(fields) = key.as_object_mut() {
                fields.remove("tags");
            }
        }
    }
}

pub fn describe(doc: &mut Json) -> Result<()> {
    project(&parse(doc)?, doc, true)
}

/// Validate every key before applying overrides or hiding a row. The returned
/// visibility list always refers to the source ordering, including hidden buttons.
pub fn bind(doc: &mut Json, role: &str, choice: &Json, preview: bool) -> Result<Vec<bool>> {
    let source = parse(doc)?;
    let decisions = choices(&json!({ (role): choice }), Some(&source))?;
    for (command, _) in choice["ir"]["commands"].fields() {
        if !source.buttons.iter().any(|b| b.id == command) {
            return Err(format!("Unknown button {command} on {}", source.id));
        }
    }
    project(&source, doc, preview)?;
    let mut hidden = Vec::with_capacity(decisions.len());
    for (button, edit) in doc["buttons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(decisions)
    {
        if edit.overridden {
            let change = &choice["overrides"][button["id"].text()];
            let fields = button.as_object_mut().unwrap();
            for name in ["action", "unavailable", "ip", "ir", "ir_allowed"] {
                fields.remove(name);
            }
            fields.extend(change.as_object().unwrap().clone());
        }
        #[cfg(feature = "ir-practice")]
        if choice["ir"]["destination"] == super::settings::RECORDER
            && choice["ir"]["commands"].contains(button["id"].text())
        {
            // A manual override is explicit. Automatic backup may only
            // stand in for the very effect that was observed.
            let action = &button["action"];
            let key = action["key"].text();
            let kind = match action["action"].text() {
                "remote.ir" => Action::Infrared,
                "remote.key" => Action::Key,
                _ => return Err("This action requires IP".into()),
            };
            if !permits_ir(source.device, kind, button["id"].text(), key)
                || (choice["mode"] == "ip_first" && kind != Action::Infrared && key != "info")
            {
                return Err("Use explicit IR or a matching Info backup".into());
            }
        }
        hidden.push(edit.hidden);
    }
    Ok(hidden)
}
