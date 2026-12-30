//! Resolve public properties once. Keep the authored input and compression
//! keys so the client can validate their original values and report their paths.
use super::*;
mod aliases;
use aliases::Names;

const INPUT: &str = "receiver.input";
const TV: &str = "tv.input";
const COMPRESSION: &str = "receiver.compression";

fn text<'a>(v: Value<'a>, k: &str) -> Option<&'a str> {
    v.get(k)?.text()
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct PropertyEdits {
    pub aliases: Vec<SwitchAlias>,
    pub scenes: Vec<SceneProperties>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct SwitchAlias {
    pub name: String,
    pub role: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SceneProperties {
    pub input_key: Option<String>,
    pub tv_input: String,
    pub compression_key: Option<String>,
    pub rule: Option<CodecCondition>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CodecCondition {
    pub equals: String,
    pub then_level: Option<String>,
    pub else_level: Option<String>,
    pub skip_unknown: bool,
}

impl Writer<'_> {
    pub fn scene_properties(&mut self, doc: Value<'_>) -> ResultDoc<PropertyEdits> {
        let names = self.names(doc)?;
        let aliases = self.switch_aliases(names, doc)?;
        let mut scenes = Vec::new();
        if let Some(items) = doc.get("scenes") {
            if items.count() > 4 {
                return Err(self.invalid(format_args!("Expected one to four scenes.")));
            }
            scenes.reserve_exact(items.count());
            for (index, scene) in items.elements().enumerate() {
                scenes.push(self.goals(scene, names, index)?);
            }
        }
        Ok(PropertyEdits { aliases, scenes })
    }

    fn goals<'a>(
        &mut self,
        scene: Value<'a>,
        names: Names<'a>,
        i: usize,
    ) -> ResultDoc<SceneProperties> {
        let mut edits = SceneProperties::default();
        let audio = scene.get("audio");
        let mut compression = audio.and_then(|a| a.get("compression")).is_some();
        if let Some(goals) = scene.get("ensure") {
            if goals.kind() != Kind::Object || goals.count() == 0 {
                return Err(self.invalid(format_args!(
                    "Expected a nonempty object at scenes[{i}].ensure"
                )));
            }
            for (name, value) in goals.members() {
                match names.resolve(name) {
                    INPUT => {
                        if scene.get("input").is_some() || edits.input_key.is_some() {
                            return Err(self.invalid(format_args!(
                                "Duplicate input goal at scenes[{i}].ensure"
                            )));
                        }
                        if value.text().is_none() {
                            return Err(self.invalid(format_args!(
                                "Expected a Denon input at scenes[{i}].ensure.{name}"
                            )));
                        }
                        edits.input_key = Some(name.into());
                    }
                    TV => {
                        let Some(port) = value.text().filter(|id| crate::bindings::tv_input(id))
                        else {
                            return Err(self.invalid(format_args!(
                                "Expected a TV input ID at scenes[{i}].ensure.{name}"
                            )));
                        };
                        if text(scene, "tv") == Some("off") {
                            return Err(self.invalid(format_args!(
                                "Cannot check TV input with TV off at scenes[{i}].ensure"
                            )));
                        }
                        edits.tv_input = port.into();
                    }
                    COMPRESSION => {
                        if audio.is_some_and(|a| a.kind() != Kind::Object) {
                            return Err(self.invalid(format_args!(
                                "Expected an audio object for scenes[{i}].ensure"
                            )));
                        }
                        if compression {
                            return Err(self.invalid(format_args!(
                                "Duplicate compression goal at scenes[{i}].ensure"
                            )));
                        }
                        compression = true;
                        edits.compression_key = Some(name.into());
                    }
                    _ => {
                        return Err(self.invalid(format_args!(
                            "Expected a scene property at scenes[{i}].ensure.{name}. Use subscenes for switches."
                        )));
                    }
                }
            }
        }
        edits.rule = self.rule(scene, names, i, compression)?;
        Ok(edits)
    }

    fn branch<'a>(
        &mut self,
        branch: Value<'a>,
        names: Names<'a>,
        i: usize,
        key: &str,
    ) -> ResultDoc<Option<&'a str>> {
        if branch.kind() != Kind::Array || branch.count() > 1 {
            return Err(self.invalid(format_args!(
                "Expected zero or one compression goal at scenes[{i}].rules[0].{key}"
            )));
        }
        let Some(entry) = branch.at(0) else {
            return Ok(None);
        };
        let value = text(entry, "value");
        if entry.count() != 2
            || text(entry, "ensure").map(|k| names.resolve(k)) != Some(COMPRESSION)
            || value.is_none()
        {
            return Err(self.invalid(format_args!(
                "Expected a compression property and value at scenes[{i}].rules[0].{key}"
            )));
        }
        Ok(value)
    }
    fn rule(
        &mut self,
        scene: Value<'_>,
        names: Names<'_>,
        i: usize,
        compression: bool,
    ) -> ResultDoc<Option<CodecCondition>> {
        let Some(rules) = scene.get("rules") else {
            return Ok(None);
        };
        if text(scene, "receiver") != Some("on") {
            return Err(self.invalid(format_args!(
                "A codec rule needs receiver on at scenes[{i}].rules[0]"
            )));
        }
        if compression {
            return Err(self.invalid(format_args!(
                "Duplicate compression goal at scenes[{i}].rules[0]"
            )));
        }
        let Some(rule) = rules.at(0).filter(|_| rules.count() == 1) else {
            return Err(self.invalid(format_args!(
                "Expected exactly one rule at scenes[{i}].rules[0]"
            )));
        };
        let (Some(test), Some(yes), Some(no), Some(unknown)) = (
            rule.get("if"),
            rule.get("then"),
            rule.get("else"),
            rule.get("unknown"),
        ) else {
            return Err(self.invalid(format_args!(
                "Expected after_route with if, then, else and unknown at scenes[{i}].rules[0]"
            )));
        };
        if rule.count() != 5 || text(rule, "when") != Some("after_route") {
            return Err(self.invalid(format_args!(
                "Expected after_route with if, then, else and unknown at scenes[{i}].rules[0]"
            )));
        }
        let Some(codec) = text(test, "equals").filter(|_| {
            test.count() == 3
                && text(test, "device") == Some("denon")
                && text(test, "field") == Some("signal.codec")
        }) else {
            return Err(self.invalid(format_args!(
                "Expected Denon signal.codec equality at scenes[{i}].rules[0].if"
            )));
        };
        if codec.is_empty()
            || codec.len() > 64
            || codec.starts_with(' ')
            || codec.ends_with(' ')
            || codec.bytes().any(|b| !(32..=126).contains(&b))
        {
            return Err(self.invalid(format_args!(
                "Expected a codec name at scenes[{i}].rules[0].if.equals"
            )));
        }
        let skip = match unknown.text() {
            Some("skip") => true,
            Some("fail") => false,
            _ => {
                return Err(self.invalid(format_args!(
                    "Expected skip or fail at scenes[{i}].rules[0].unknown"
                )));
            }
        };
        let yes = self.branch(yes, names, i, "then")?;
        let no = self.branch(no, names, i, "else")?;
        if yes.is_none() && no.is_none() {
            return Err(self.invalid(format_args!(
                "Expected a compression goal in at least one branch at scenes[{i}].rules[0]"
            )));
        }
        Ok(Some(CodecCondition {
            equals: codec.into(),
            skip_unknown: skip,
            then_level: yes.map(str::to_owned),
            else_level: no.map(str::to_owned),
        }))
    }
}
