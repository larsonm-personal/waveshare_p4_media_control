//! Validate public setter/readback pairs and resolve goals against this
//! document. Protocol-specific label conversion remains with the client.
use super::*;
use bounded_json::quoted;
const INPUT: &str = "receiver.input";
const TV: &str = "tv.input";
const COMPRESSION: &str = "receiver.compression";

fn text<'a>(v: Value<'a>, k: &str) -> Option<&'a str> {
    v.get(k)?.text()
}

fn pair<'a>(spec: Value<'a>, switches: Option<Value<'a>>) -> Option<&'a str> {
    let (set, read) = (spec.get("set")?, spec.get("read")?);
    let device = text(set, "device")?;
    if text(read, "device")? != device {
        return None;
    }
    match (
        device,
        text(set, "action")?,
        text(read, "field")?,
        set.count(),
        read.count(),
    ) {
        ("denon", "input", "main_zone.input", 2, 2) => Some(INPUT),
        ("denon", "compression", "signal.compression", 2, 2) => Some(COMPRESSION),
        ("home_assistant", "switch", "state", 3, 3) => {
            let role = text(set, "target")?;
            (text(read, "target") == Some(role) && switches?.get(role).is_some()).then_some(role)
        }
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct Names<'a> {
    aliases: Option<Value<'a>>,
    switches: Option<Value<'a>>,
}
impl<'a> Names<'a> {
    fn resolve(self, key: &'a str) -> &'a str {
        self.aliases
            .and_then(|v| v.get(key))
            .and_then(|spec| pair(spec, self.switches))
            .unwrap_or(key)
    }
    fn entries(self) -> impl Iterator<Item = (&'a str, Value<'a>)> {
        self.aliases.into_iter().flat_map(Value::members)
    }
}
impl Writer<'_> {
    fn names(&mut self, names: Names<'_>) -> ResultDoc {
        if names.aliases.is_some_and(|v| v.kind() != Kind::Object) {
            return Err(self.invalid(format_args!("Expected an object at properties.")));
        }
        for (name, spec) in names.entries() {
            if name.is_empty()
                || name.len() > 64
                || !name.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-')
                })
            {
                return Err(self.invalid(format_args!("Invalid name in properties.")));
            }
            if spec.count() != 2 || spec.get("set").is_none() || spec.get("read").is_none() {
                return Err(
                    self.invalid(format_args!("Expected set and read at properties.{name}"))
                );
            }
            let Some(key) = pair(spec, names.switches) else {
                return Err(self.invalid(format_args!(
                    "Unsupported setter or incompatible readback at properties.{name}"
                )));
            };
            if (matches!(name, INPUT | TV | COMPRESSION)
                || names.switches.and_then(|v| v.get(name)).is_some())
                && key != name
            {
                return Err(self.invalid(format_args!("Cannot redirect built-in property {name}")));
            }
        }
        Ok(())
    }
    fn scene_fields(&mut self, names: Names<'_>) -> ResultDoc {
        self.write_str(r#"{"receiver.input":"input","receiver.compression":"compression","tv.input":"tvInput""#)?;
        for (name, _) in names.entries() {
            if matches!(name, INPUT | TV | COMPRESSION) {
                continue;
            }
            let field = match names.resolve(name) {
                INPUT => "input",
                COMPRESSION => "compression",
                _ => continue,
            };
            write!(self, ",\"{name}\":\"{field}\"")?;
        }
        self.write_char('}')?;
        Ok(())
    }
    fn remap(&mut self, names: Names<'_>, doc: Value<'_>) -> ResultDoc {
        self.write_char('{')?;
        let mut first = true;
        if names.entries().next().is_some()
            && let Some(groups) = doc.get("subscenes")
        {
            for (id, group) in groups.members() {
                let Some(set) = group.get("set").filter(|s| s.kind() == Kind::Object) else {
                    continue;
                };
                if !first {
                    self.write_char(',')?;
                }
                first = false;
                quoted(self, id)?;
                self.write_str(":{")?;
                for (index, (name, value)) in set.members().enumerate() {
                    let role = names.resolve(name);
                    if set
                        .members()
                        .take(index)
                        .any(|(k, _)| names.resolve(k) == role)
                    {
                        return Err(self.invalid(format_args!(
                            "Duplicate switch goal for {role} in subscenes.{id}"
                        )));
                    }
                    if index != 0 {
                        self.write_char(',')?;
                    }
                    quoted(self, role)?;
                    self.write_char(':')?;
                    value.write_json(self, false)?;
                }
                self.write_char('}')?;
            }
        }
        self.write_char('}')?;
        Ok(())
    }
    fn goals(&mut self, scene: Value<'_>, names: Names<'_>, i: usize) -> ResultDoc<bool> {
        let audio = scene.get("audio");
        let mut compression = audio.and_then(|a| a.get("compression")).is_some();
        let Some(goals) = scene.get("ensure") else {
            return Ok(compression);
        };
        if goals.kind() != Kind::Object || goals.count() == 0 {
            return Err(self.invalid(format_args!(
                "Expected a nonempty object at scenes[{i}].ensure"
            )));
        }
        let mut input = scene.get("input").is_some();
        for (name, value) in goals.members() {
            match names.resolve(name){
                INPUT=>{
                    if input {return Err(self.invalid(format_args!("Duplicate input goal at scenes[{i}].ensure")));}
                    input=true;
                    if value.text().is_none() {
                        return Err(self.invalid(format_args!("Expected a Denon input at scenes[{i}].ensure.{name}")));
                    }
                    self.write_str(r#","input":"#)?;
                    quoted(self,name)?;
                }
                TV=>{
                    if !value.text().is_some_and(crate::bindings::tv_input) {
                        return Err(self.invalid(format_args!("Expected a TV input ID at scenes[{i}].ensure.{name}")));
                    }
                    if text(scene,"tv")==Some("off") {
                        return Err(self.invalid(format_args!("Cannot check TV input with TV off at scenes[{i}].ensure")));
                    }
                    self.write_str(r#","tv":"#)?;
                    value.write_json(self,false)?;
                }
                COMPRESSION=>{
                    if audio.is_some_and(|a|a.kind()!=Kind::Object){
                        return Err(self.invalid(format_args!("Expected an audio object for scenes[{i}].ensure")));
                    }
                    if compression {
                        return Err(self.invalid(format_args!("Duplicate compression goal at scenes[{i}].ensure")));
                    }
                    compression=true;
                    self.write_str(r#","compression":"#)?;
                    value.write_json(self,false)?;
                }
                _=>return Err(self.invalid(format_args!("Expected a scene property at scenes[{i}].ensure.{name}. Use subscenes for switches."))),
            }
        }
        Ok(compression)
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
    ) -> ResultDoc {
        let Some(rules) = scene.get("rules") else {
            return Ok(());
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
        self.write_str(r#","codec":"#)?;
        quoted(self, codec)?;
        write!(self, ",\"skip\":{skip}")?;
        for (field, value) in [("then", yes), ("else", no)] {
            if let Some(value) = value {
                write!(self, ",\"{field}\":")?;
                quoted(self, value)?;
            }
        }
        Ok(())
    }
    pub(super) fn properties(&mut self, doc: Value<'_>, editor: bool) -> ResultDoc {
        self.fields(doc, &["switches", "properties", "subscenes", "scenes"])?;
        let names = Names {
            switches: doc.get("switches"),
            aliases: doc.get("properties"),
        };
        self.names(names)?;
        if editor {
            return self.scene_fields(names);
        }
        self.write_str(r#"{"sets":"#)?;
        self.remap(names, doc)?;
        self.write_str(r#","checks":["#)?;
        if let Some(scenes) = doc.get("scenes") {
            for (i, scene) in scenes.elements().enumerate() {
                if i != 0 {
                    self.write_char(',')?;
                }
                write!(self, "{{\"slot\":{i}")?;
                let compression = self.goals(scene, names, i)?;
                self.rule(scene, names, i, compression)?;
                self.write_char('}')?;
            }
        }
        self.write_str("]}")?;
        Ok(())
    }
}
