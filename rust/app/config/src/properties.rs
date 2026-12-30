//! Validate all protocol values before removing the public property names.
//! Both the preview command and room installation use this conversion.
use super::{CodecRule, validation::resolve_fields, wheel::remove};
use crate::prelude::*;
use avr_control::Input;
use puck_policy::documents::{SceneProperties, SwitchAlias};

pub fn scene_fields(source: &Json) -> Result<Json> {
    resolve_fields(source, &["switches", "properties"], |writer, value| {
        let mut fields = Json::object();
        for (name, kind) in writer.scene_fields(value)? {
            fields.set(name, kind);
        }
        Ok(fields)
    })
}

/// Readbacks checked after input selection. The protocol clients own
/// the conversion from an authored level or source into a command.
#[derive(Debug)]
pub struct SceneCheck {
    pub tv_input: String,
    pub rule: Option<CodecRule>,
}

struct Prepared {
    input: Option<Input>,
    compression_key: Option<String>,
    check: SceneCheck,
}

impl Prepared {
    fn read(i: usize, item: &Json, change: SceneProperties) -> Result<Self> {
        let input = match change.input_key {
            Some(key) => {
                let source = item["ensure"][&key].text();
                let value = Input::from_source(source)
                    .ok_or_else(|| format!("Expected a Denon input at scenes[{i}].ensure.{key}"))?;
                Some(value)
            }
            None => None,
        };
        let rule = change
            .rule
            .map(|rule| CodecRule::read(i, rule))
            .transpose()?;
        Ok(Self {
            input,
            compression_key: change.compression_key,
            check: SceneCheck {
                tv_input: change.tv_input,
                rule,
            },
        })
    }

    fn apply(self, item: &mut Json) -> SceneCheck {
        if let Some(input) = self.input {
            item.set("input", input.label());
        }
        if let Some(key) = self.compression_key {
            let level = item["ensure"][&key].take();
            item["audio"]["compression"] = level;
        }
        remove(item, "ensure");
        remove(item, "rules");
        self.check
    }
}

fn rename_switches(plan: &mut Json, aliases: &[SwitchAlias]) {
    if aliases.is_empty() {
        return;
    }
    let Some(groups) = plan.get_mut("subscenes").and_then(Json::as_object_mut) else {
        return;
    };
    for group in groups.values_mut() {
        let Some(set) = group.get_mut("set").and_then(Json::as_object_mut) else {
            continue;
        };
        for alias in aliases {
            if let Some(value) = set.remove(&alias.name) {
                set.insert(alias.role.clone(), value);
            }
        }
    }
}

pub fn expand(plan: &mut Json) -> Result<Vec<SceneCheck>> {
    let edits = resolve_fields(
        plan,
        &["switches", "properties", "subscenes", "scenes"],
        |writer, value| writer.scene_properties(value),
    )?;
    let mut prepared = Vec::with_capacity(edits.scenes.len());
    for (i, change) in edits.scenes.into_iter().enumerate() {
        let item = plan["scenes"].get(i).ok_or("Invalid scene entry")?;
        prepared.push(Prepared::read(i, item, change)?);
    }

    remove(plan, "properties");
    rename_switches(plan, &edits.aliases);
    let mut checks = Vec::with_capacity(prepared.len());
    for (i, scene) in prepared.into_iter().enumerate() {
        checks.push(scene.apply(&mut plan["scenes"][i]));
    }
    Ok(checks)
}
