//! Public setter/readback pairs. The scene loader and Webmin editor
//! always use the same built-in names and alias checks.
use super::*;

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
pub(super) struct Names<'a> {
    aliases: Option<Value<'a>>,
    switches: Option<Value<'a>>,
}
impl<'a> Names<'a> {
    pub(super) fn resolve(self, key: &'a str) -> &'a str {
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
    pub(super) fn names<'a>(&mut self, doc: Value<'a>) -> ResultDoc<Names<'a>> {
        self.fields(doc, &["switches", "properties", "subscenes", "scenes"])?;
        let names = Names {
            aliases: doc.get("properties"),
            switches: doc.get("switches"),
        };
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
        Ok(names)
    }

    /// Borrow the public names while the editor builds its response.
    pub fn scene_fields<'a>(&mut self, doc: Value<'a>) -> ResultDoc<Vec<(&'a str, &'static str)>> {
        let names = self.names(doc)?;
        let mut fields = vec![
            (INPUT, "input"),
            (COMPRESSION, "compression"),
            (TV, "tvInput"),
        ];
        for (name, _) in names.entries() {
            if matches!(name, INPUT | TV | COMPRESSION) {
                continue;
            }
            let field = match names.resolve(name) {
                INPUT => "input",
                COMPRESSION => "compression",
                _ => continue,
            };
            fields.push((name, field));
        }
        Ok(fields)
    }

    /// Reject collisions before the caller moves any authored switch goal.
    /// Each alias points at a built-in name or a real role, never another alias.
    pub(super) fn switch_aliases(
        &mut self,
        names: Names<'_>,
        doc: Value<'_>,
    ) -> ResultDoc<Vec<SwitchAlias>> {
        let mut aliases = Vec::new();
        let Some(groups) = doc.get("subscenes") else {
            return Ok(aliases);
        };
        if names.entries().next().is_none() {
            return Ok(aliases);
        }
        for (id, group) in groups.members() {
            let Some(set) = group.get("set").filter(|s| s.kind() == Kind::Object) else {
                continue;
            };
            for (index, (name, _)) in set.members().enumerate() {
                let role = names.resolve(name);
                if set
                    .members()
                    .take(index)
                    .any(|(key, _)| names.resolve(key) == role)
                {
                    return Err(self.invalid(format_args!(
                        "Duplicate switch goal for {role} in subscenes.{id}"
                    )));
                }
            }
        }
        for (name, _) in names.entries() {
            let role = names.resolve(name);
            if name != role {
                aliases.push(SwitchAlias {
                    name: name.into(),
                    role: role.into(),
                });
            }
        }
        Ok(aliases)
    }
}
