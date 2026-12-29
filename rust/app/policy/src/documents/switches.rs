//! Resolve public outlet roles once, before any scene can run. All row
//! indices refer to the caller's sorted document for this invocation.
//! Output storage doubles as scratch for guard and phase expansion.
use super::*;
use core::ops::Range;

const ROW: usize = core::mem::size_of::<[u32; 5]>();

#[derive(Clone, Copy, Default)]
struct Step {
    kind: u32,
    slot: u32,
    group: u32,
    delay: u32,
    flags: u32,
}

impl Step {
    fn new(kind: u32, slot: usize) -> Self {
        Self {
            kind,
            slot: slot as u32,
            ..Default::default()
        }
    }
    fn encode(self, dest: &mut [u8]) {
        let fields = [self.kind, self.slot, self.group, self.delay, self.flags];
        for (value, bytes) in fields.into_iter().zip(dest.as_chunks_mut::<4>().0) {
            bytes.copy_from_slice(&value.to_ne_bytes());
        }
    }
    fn decode(bytes: &[u8]) -> Self {
        let mut fields = [0; 5];
        for (field, bytes) in fields.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *field = u32::from_ne_bytes(*bytes);
        }
        let [kind, slot, group, delay, flags] = fields;
        Self {
            kind,
            slot,
            group,
            delay,
            flags,
        }
    }
    fn on(self) -> bool {
        self.flags & TASK_ON != 0
    }
    fn required(self) -> bool {
        self.flags & TASK_REQUIRED != 0
    }
}

pub(super) fn id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && !text.starts_with('-')
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}
fn title(text: &str) -> bool {
    text.len() <= 64
        && !text.trim_matches(' ').is_empty()
        && text.bytes().all(|b| b >= 32 && b != 127)
}

fn named<'a>(map: Option<Value<'a>>) -> impl Iterator<Item = (&'a str, Value<'a>)> {
    map.into_iter().flat_map(Value::members)
}

impl Writer<'_> {
    fn entries(&self) -> usize {
        self.used / ROW
    }
    fn at(&self, i: usize) -> Step {
        Step::decode(&self.buf[i * ROW..(i + 1) * ROW])
    }
    fn update(&mut self, i: usize, step: Step) {
        step.encode(&mut self.buf[i * ROW..(i + 1) * ROW]);
    }
    fn push(&mut self, step: Step) -> ResultDoc {
        if self.buf.len() - self.used < ROW {
            self.used = 0;
            return Err(Failure::Capacity);
        }
        self.update(self.entries(), step);
        self.used += ROW;
        Ok(())
    }
    fn object_fields(
        &mut self,
        obj: Value<'_>,
        path: fmt::Arguments<'_>,
        names: &[&str],
    ) -> ResultDoc {
        if obj.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at {path}")));
        }
        for (key, _) in obj.members() {
            if !names.contains(&key) {
                // Do not echo an unbounded field name or any of its contents.
                if key.len() > 64 || key.bytes().any(|b| b < 32 || b == 127) {
                    return Err(
                        self.fail(Failure::Unknown, format_args!("Unknown field in {path}"))
                    );
                }
                return Err(self.fail(
                    Failure::Unknown,
                    format_args!("Unknown field in {path}.{key}"),
                ));
            }
        }
        Ok(())
    }
    fn map<'a>(&mut self, obj: Value<'a>, key: &str) -> ResultDoc<Option<Value<'a>>> {
        let item = obj.get(key);
        if item.is_some_and(|v| v.kind() != Kind::Object) {
            return Err(self.invalid(format_args!("Expected an object at {key}")));
        }
        Ok(item)
    }
    fn label(&mut self, field: Value<'_>, kind: &str, name: &str) -> ResultDoc {
        if !id(name) {
            return Err(self.invalid(format_args!("Invalid ID at {kind}")));
        }
        if !field.get("label").and_then(Value::text).is_some_and(title) {
            return Err(self.invalid(format_args!("Invalid label at {kind}.{name}")));
        }
        Ok(())
    }
    fn delay(&mut self, v: Value<'_>, path: fmt::Arguments<'_>) -> ResultDoc<u32> {
        v.integer()
            .filter(|x| (0..=60000).contains(x))
            .map(|n| n as u32)
            .ok_or_else(|| self.invalid(format_args!("Expected 0 to 60000 ms at {path}")))
    }
    fn roles(&mut self, doc: Value<'_>, switches: Option<Value<'_>>) -> ResultDoc {
        for (i, (key, item)) in named(switches).enumerate() {
            self.object_fields(
                item,
                format_args!("switches.{key}"),
                &["label", "via", "feedback"],
            )?;
            if item.get("via").and_then(Value::text) != Some("home_assistant") {
                return Err(self.invalid(format_args!(
                    "Expected home_assistant at switches.{key}.via"
                )));
            }
            if item
                .get("feedback")
                .is_some_and(|v| v.text() != Some("state"))
            {
                return Err(self.invalid(format_args!("Expected state at switches.{key}.feedback")));
            }
            self.label(item, "switches", key)?;
            self.push(Step::new(STEP_SWITCH, i))?;
        }
        for (i, (key, item)) in named(self.map(doc, "lighting_scenes")?).enumerate() {
            self.object_fields(item, format_args!("lighting_scenes.{key}"), &["label"])?;
            if switches.and_then(|v| v.get(key)).is_some() {
                return Err(self.invalid(format_args!(
                    "Role also used by a switch at lighting_scenes.{key}"
                )));
            }
            self.label(item, "lighting_scenes", key)?;
            self.push(Step::new(STEP_LIGHT, i))?;
        }
        Ok(())
    }
    fn protect(&mut self, slot: u32) {
        let mut role = self.at(slot as usize);
        role.flags |= TASK_GUARDED;
        self.update(slot as usize, role);
    }
    fn groups(&mut self, defs: &Definitions<'_>) -> ResultDoc {
        for (group, (key, item)) in named(defs.groups).enumerate() {
            self.object_fields(
                item,
                format_args!("subscenes.{key}"),
                &["label", "set", "required", "receiver_on_ms"],
            )?;
            let values = self
                .map(item, "set")?
                .filter(|v| v.count() != 0)
                .ok_or_else(|| {
                    self.invalid(format_args!("Missing or empty set at subscenes.{key}"))
                })?;
            let required = match item.get("required") {
                None => true,
                Some(v) => v.as_bool().ok_or_else(|| {
                    self.invalid(format_args!(
                        "Expected true or false at subscenes.{key}.required"
                    ))
                })?,
            };
            let delay = match item.get("receiver_on_ms") {
                None => 0,
                Some(v) => self.delay(v, format_args!("subscenes.{key}.receiver_on_ms"))?,
            };
            self.label(item, "subscenes", key)?;
            self.push(Step::new(STEP_GROUP, group))?;
            let mut any_on = false;
            for (name, state) in values.members() {
                let slot = named(defs.switches)
                    .position(|(k, _)| k == name)
                    .ok_or_else(|| {
                        self.invalid(format_args!("Unknown switch {name} in subscenes.{key}"))
                    })?;
                let on = match state.text() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => {
                        return Err(self.invalid(format_args!(
                            "Expected on or off at subscenes.{key}.set.{name}"
                        )));
                    }
                };
                any_on |= on;
                let mut step = Step::new(STEP_OUTLET, slot);
                step.group = group as u32;
                if required {
                    step.flags |= TASK_REQUIRED;
                }
                if on {
                    step.flags |= TASK_ON;
                    step.delay = delay;
                }
                if step.delay != 0 {
                    self.protect(step.slot);
                }
                self.push(step)?;
            }
            if delay != 0 && !any_on {
                return Err(self.invalid(format_args!(
                    "receiver_on_ms needs an on target in subscenes.{key}"
                )));
            }
        }
        Ok(())
    }
    fn lookup(
        &mut self,
        defs: &Definitions<'_>,
        reference: Value<'_>,
        path: fmt::Arguments<'_>,
    ) -> ResultDoc<usize> {
        let key = reference
            .text()
            .filter(|key| id(key))
            .ok_or_else(|| self.invalid(format_args!("Invalid ID at {path}")))?;
        named(defs.groups)
            .position(|(name, _)| name == key)
            .ok_or_else(|| self.invalid(format_args!("Unknown sub-scene {key} in {path}")))
    }
    fn guard(&mut self, defs: &Definitions<'_>, item: Value<'_>) -> ResultDoc {
        self.object_fields(
            item,
            format_args!("receiver_guard"),
            &["before_power_change", "off_lead_ms"],
        )?;
        let (Some(reference), Some(lead)) =
            (item.get("before_power_change"), item.get("off_lead_ms"))
        else {
            return Err(self.invalid(format_args!("Incomplete receiver_guard")));
        };
        let group = self.lookup(defs, reference, format_args!("receiver_guard"))?;
        let delay = self.delay(lead, format_args!("receiver_guard.off_lead_ms"))?;
        self.push(Step {
            kind: STEP_LEAD,
            delay,
            ..Default::default()
        })?;
        for i in defs.targets.clone() {
            let mut task = self.at(i);
            if task.kind != STEP_OUTLET || task.group as usize != group {
                continue;
            }
            if task.on() || !task.required() {
                return Err(
                    self.invalid(format_args!("receiver_guard needs required off targets."))
                );
            }
            self.protect(task.slot);
            task.kind = STEP_GUARD;
            self.push(task)?;
        }
        Ok(())
    }
    fn phase(
        &mut self,
        defs: &Definitions<'_>,
        refs: Option<Value<'_>>,
        path: fmt::Arguments<'_>,
        before: bool,
        keep: bool,
    ) -> ResultDoc<Range<usize>> {
        let start = self.entries();
        let Some(refs) = refs else {
            return Ok(start..start);
        };
        if refs.kind() != Kind::Array {
            return Err(self.invalid(format_args!("Expected a list at {path}")));
        }
        let kind = if before { STEP_BEFORE } else { STEP_AFTER };
        for (position, reference) in refs.elements().enumerate() {
            if refs
                .elements()
                .take(position)
                .any(|r| r.text() == reference.text())
            {
                continue;
            }
            let group = self.lookup(defs, reference, path)?;
            if keep {
                self.push(Step::new(
                    if before {
                        STEP_REF_BEFORE
                    } else {
                        STEP_REF_AFTER
                    },
                    group,
                ))?;
            }
            for i in defs.targets.clone() {
                let mut task = self.at(i);
                if task.kind != STEP_OUTLET || task.group as usize != group {
                    continue;
                }
                if before && task.delay != 0 {
                    return Err(self.invalid(format_args!(
                        "receiver_on_ms requires after_route in {path}"
                    )));
                }
                if before && task.on() && defs.guard.clone().any(|j| self.at(j).slot == task.slot) {
                    let role = defs.name(task.slot);
                    return Err(self.invalid(format_args!(
                        "Guarded switch {role} cannot turn on in {path}"
                    )));
                }
                task.kind = kind;
                if let Some(j) = (start..self.entries()).find(|j| {
                    let other = self.at(*j);
                    other.kind == kind && other.slot == task.slot
                }) {
                    let mut prev = self.at(j);
                    if prev.on() != task.on() {
                        let role = defs.name(task.slot);
                        return Err(
                            self.invalid(format_args!("Conflicting states for {role} in {path}"))
                        );
                    }
                    prev.flags |= task.flags;
                    prev.delay = prev.delay.max(task.delay);
                    self.update(j, prev);
                } else {
                    self.push(task)?;
                }
            }
        }
        Ok(start..self.entries())
    }

    fn phases(
        &mut self,
        defs: &Definitions<'_>,
        item: Option<Value<'_>>,
        path: fmt::Arguments<'_>,
        receiver: &str,
        keep: bool,
    ) -> ResultDoc {
        let before = self.phase(
            defs,
            item.and_then(|x| x.get("before")),
            format_args!("{path}.before"),
            true,
            keep,
        )?;
        let after = self.phase(
            defs,
            item.and_then(|x| x.get("after_route")),
            format_args!("{path}.after_route"),
            false,
            keep,
        )?;
        if receiver != "on" && after.clone().any(|i| self.at(i).delay != 0) {
            return Err(self.invalid(format_args!(
                "receiver_on_ms requires receiver on in {path}"
            )));
        }
        for i in defs.guard.clone() {
            let slot = self.at(i).slot;
            if receiver == "off"
                && !before
                    .clone()
                    .map(|j| self.at(j))
                    .any(|t| t.kind == STEP_BEFORE && t.slot == slot && t.required())
            {
                let role = defs.name(slot);
                return Err(self.invalid(format_args!(
                    "Missing required off for {role} in {path}.before"
                )));
            }
            if receiver != "on"
                && after
                    .clone()
                    .map(|j| self.at(j))
                    .any(|t| t.kind == STEP_AFTER && t.slot == slot && t.on())
            {
                let role = defs.name(slot);
                return Err(self.invalid(format_args!(
                    "Guarded switch {role} requires receiver on in {path}"
                )));
            }
        }
        Ok(())
    }

    pub(super) fn switches(&mut self, doc: Value<'_>) -> ResultDoc {
        self.version(doc)?;
        self.object_fields(doc, format_args!("wheel"), PLAN)?;
        let switches = self.map(doc, "switches")?;
        self.roles(doc, switches)?;
        let mut defs = Definitions {
            switches,
            groups: self.map(doc, "subscenes")?,
            targets: 0..0,
            guard: 0..0,
        };
        let start = self.entries();
        self.groups(&defs)?;
        defs.targets = start..self.entries();
        if let Some(item) = doc.get("receiver_guard") {
            let start = self.entries();
            self.guard(&defs, item)?;
            // The first entry carries the minimum off lead.
            defs.guard = start + 1..self.entries();
        }
        for (section, receiver, kind) in [
            ("new_scene_defaults", "on", STEP_DEFAULTS),
            ("all_off", "off", STEP_SCENE),
        ] {
            let item = self.map(doc, section)?;
            if let Some(obj) = item {
                self.object_fields(obj, format_args!("{section}"), &["before", "after_route"])?;
            }
            self.push(Step::new(kind, 0))?;
            self.phases(
                &defs,
                item,
                format_args!("{section}"),
                receiver,
                kind == STEP_DEFAULTS,
            )?;
        }
        let scenes = doc
            .get("scenes")
            .ok_or_else(|| self.invalid(format_args!("Missing scenes.")))?;
        if scenes.kind() != Kind::Array || !(1..=4).contains(&scenes.count()) {
            return Err(self.invalid(format_args!("Expected one to four scenes.")));
        }
        for (i, scene) in scenes.elements().enumerate() {
            let key = scene
                .get("id")
                .and_then(Value::text)
                .filter(|k| id(k))
                .ok_or_else(|| self.invalid(format_args!("Invalid ID at scenes")))?;
            if key == "off"
                || scenes
                    .elements()
                    .take(i)
                    .any(|x| x.get("id").and_then(Value::text) == Some(key))
            {
                return Err(self.invalid(format_args!("Duplicate or reserved scene ID {key}")));
            }
            self.object_fields(
                scene,
                format_args!("scenes.{key}"),
                &[
                    "id",
                    "label",
                    "receiver",
                    "tv",
                    "input",
                    "audio",
                    "playback",
                    "before",
                    "after_route",
                ],
            )?;
            let receiver = scene
                .get("receiver")
                .and_then(Value::text)
                .filter(|s| matches!(*s, "on" | "off" | "leave"))
                .ok_or_else(|| self.invalid(format_args!("Invalid receiver at scenes.{key}")))?;
            self.label(scene, "scenes", key)?;
            self.push(Step::new(STEP_SCENE, i + 1))?;
            self.phases(
                &defs,
                Some(scene),
                format_args!("scenes.{key}"),
                receiver,
                false,
            )?;
        }
        Ok(())
    }
}

struct Definitions<'a> {
    switches: Option<Value<'a>>,
    groups: Option<Value<'a>>,
    targets: Range<usize>,
    guard: Range<usize>,
}
impl Definitions<'_> {
    fn name(&self, slot: u32) -> &str {
        named(self.switches)
            .nth(slot as usize)
            .map_or("", |(k, _)| k)
    }
}
