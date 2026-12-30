//! Resolve a public switch document directly into the plan the room uses.
//! The public parser owns validation. Account links stay in the product.
use super::*;
use crate::switches::{
    Group, GroupRefs, Phase, PhaseError, Phases, Plan, Resolved, Roles, Scene, Switch, Target,
};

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

/// Bound the expanded plan as well as the size of the input. A compact
/// file can reference the same large group from several scenes.
struct Budget(usize);
impl Budget {
    fn charge(&mut self, entries: usize) -> ResultDoc {
        self.0 = self.0.checked_sub(entries).ok_or(Failure::Capacity)?;
        Ok(())
    }
}

impl Writer<'_> {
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
    fn label<'a>(&mut self, field: Value<'a>, kind: &str, name: &str) -> ResultDoc<&'a str> {
        if !id(name) {
            return Err(self.invalid(format_args!("Invalid ID at {kind}")));
        }
        field
            .get("label")
            .and_then(Value::text)
            .filter(|value| title(value))
            .ok_or_else(|| self.invalid(format_args!("Invalid label at {kind}.{name}")))
    }
    fn delay(&mut self, v: Value<'_>, path: fmt::Arguments<'_>) -> ResultDoc<u32> {
        v.integer()
            .filter(|x| (0..=60000).contains(x))
            .map(|n| n as u32)
            .ok_or_else(|| self.invalid(format_args!("Expected 0 to 60000 ms at {path}")))
    }
    fn roles(&mut self, doc: Value<'_>, budget: &mut Budget) -> ResultDoc<Roles> {
        let mut roles = Roles::default();
        let switches = self.map(doc, "switches")?;
        for (key, item) in named(switches) {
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
            let label = self.label(item, "switches", key)?;
            budget.charge(1)?;
            roles.switches.push(Switch {
                id: key.into(),
                label: label.into(),
                guarded: false,
            });
        }
        for (key, item) in named(self.map(doc, "lighting_scenes")?) {
            self.object_fields(item, format_args!("lighting_scenes.{key}"), &["label"])?;
            if switches.and_then(|v| v.get(key)).is_some() {
                return Err(self.invalid(format_args!(
                    "Role also used by a switch at lighting_scenes.{key}"
                )));
            }
            let label = self.label(item, "lighting_scenes", key)?;
            budget.charge(1)?;
            roles.lighting.insert(key.into(), label.into());
        }
        Ok(roles)
    }

    fn groups(&mut self, doc: Value<'_>, plan: &mut Plan, budget: &mut Budget) -> ResultDoc {
        for (key, item) in named(self.map(doc, "subscenes")?) {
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
            let label = self.label(item, "subscenes", key)?;
            budget.charge(1 + values.count())?;
            let mut targets = Vec::with_capacity(values.count());
            for (name, state) in values.members() {
                let slot = plan
                    .roles
                    .switches
                    .iter()
                    .position(|s| s.id == name)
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
                let receiver_on_ms = if on { delay } else { 0 };
                if receiver_on_ms > 0 {
                    plan.roles.switches[slot].guarded = true;
                }
                targets.push(Target {
                    slot,
                    group: plan.groups.len(),
                    on,
                    required,
                    receiver_on_ms,
                });
            }
            if delay != 0 && !targets.iter().any(|t| t.on) {
                return Err(self.invalid(format_args!(
                    "receiver_on_ms needs an on target in subscenes.{key}"
                )));
            }
            plan.groups.push(Group {
                id: key.into(),
                label: label.into(),
                targets,
            });
        }
        Ok(())
    }

    fn lookup(
        &mut self,
        plan: &Plan,
        reference: Value<'_>,
        path: fmt::Arguments<'_>,
    ) -> ResultDoc<usize> {
        let key = reference
            .text()
            .filter(|key| id(key))
            .ok_or_else(|| self.invalid(format_args!("Invalid ID at {path}")))?;
        plan.groups
            .iter()
            .position(|group| group.id == key)
            .ok_or_else(|| self.invalid(format_args!("Unknown sub-scene {key} in {path}")))
    }

    fn guard(&mut self, plan: &mut Plan, item: Value<'_>, budget: &mut Budget) -> ResultDoc {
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
        let group = self.lookup(plan, reference, format_args!("receiver_guard"))?;
        plan.off_lead_ms = self.delay(lead, format_args!("receiver_guard.off_lead_ms"))?;
        let targets = &plan.groups[group].targets;
        budget.charge(1 + targets.len())?;
        for task in targets {
            if task.on || !task.required {
                return Err(
                    self.invalid(format_args!("receiver_guard needs required off targets."))
                );
            }
            plan.roles.switches[task.slot].guarded = true;
        }
        plan.before_power_change.clone_from(targets);
        Ok(())
    }

    fn references(
        &mut self,
        plan: &Plan,
        refs: Option<Value<'_>>,
        path: fmt::Arguments<'_>,
    ) -> ResultDoc<Vec<usize>> {
        let mut ids = Vec::new();
        let Some(refs) = refs else {
            return Ok(ids);
        };
        if refs.kind() != Kind::Array {
            return Err(self.invalid(format_args!("Expected a list at {path}")));
        }
        for reference in refs.elements() {
            let group = self.lookup(plan, reference, path)?;
            if !ids.contains(&group) {
                ids.push(group);
            }
        }
        Ok(ids)
    }

    fn phase(
        &mut self,
        plan: &Plan,
        groups: &[usize],
        phase: Phase,
        path: fmt::Arguments<'_>,
    ) -> ResultDoc<Vec<Target>> {
        plan.expand(groups, phase).map_err(|error| match error {
            PhaseError::Delayed(_) => self.invalid(format_args!(
                "receiver_on_ms requires after_route in {path}"
            )),
            PhaseError::Guarded(slot) => self.invalid(format_args!(
                "Guarded switch {} cannot turn on in {path}",
                plan.roles.switches[slot].id
            )),
            PhaseError::Conflict(slot) => self.invalid(format_args!(
                "Conflicting states for {} in {path}",
                plan.roles.switches[slot].id
            )),
            PhaseError::Unknown(_) => self.invalid(format_args!("Unknown sub-scene in {path}")),
        })
    }

    fn phases(
        &mut self,
        plan: &Plan,
        item: Option<Value<'_>>,
        path: fmt::Arguments<'_>,
        receiver: &str,
        budget: &mut Budget,
    ) -> ResultDoc<(Phases, GroupRefs)> {
        let refs = GroupRefs {
            before: self.references(
                plan,
                item.and_then(|x| x.get("before")),
                format_args!("{path}.before"),
            )?,
            after_route: self.references(
                plan,
                item.and_then(|x| x.get("after_route")),
                format_args!("{path}.after_route"),
            )?,
        };
        let before = self.phase(
            plan,
            &refs.before,
            Phase::Before,
            format_args!("{path}.before"),
        )?;
        let after_route = self.phase(
            plan,
            &refs.after_route,
            Phase::AfterRoute,
            format_args!("{path}.after_route"),
        )?;
        budget.charge(1 + before.len() + after_route.len())?;
        if receiver != "on" && after_route.iter().any(|t| t.receiver_on_ms != 0) {
            return Err(self.invalid(format_args!(
                "receiver_on_ms requires receiver on in {path}"
            )));
        }
        for guard in &plan.before_power_change {
            let slot = guard.slot;
            let role = &plan.roles.switches[slot].id;
            if receiver == "off" && !before.iter().any(|t| t.slot == slot && t.required) {
                return Err(self.invalid(format_args!(
                    "Missing required off for {role} in {path}.before"
                )));
            }
            if receiver != "on" && after_route.iter().any(|t| t.slot == slot && t.on) {
                return Err(self.invalid(format_args!(
                    "Guarded switch {role} requires receiver on in {path}"
                )));
            }
        }
        Ok((
            Phases {
                before,
                after_route,
            },
            refs,
        ))
    }

    fn template<'a>(&mut self, doc: Value<'a>, section: &str) -> ResultDoc<Option<Value<'a>>> {
        let item = self.map(doc, section)?;
        if let Some(obj) = item {
            self.object_fields(obj, format_args!("{section}"), &["before", "after_route"])?;
        }
        Ok(item)
    }

    pub fn switch_plan(&mut self, doc: Value<'_>) -> ResultDoc<Resolved> {
        self.used = 0;
        self.version(doc)?;
        self.object_fields(doc, format_args!("wheel"), PLAN)?;
        let mut budget = Budget(4096);
        let mut plan = Plan {
            roles: self.roles(doc, &mut budget)?,
            ..Default::default()
        };
        self.groups(doc, &mut plan, &mut budget)?;
        if let Some(item) = doc.get("receiver_guard") {
            self.guard(&mut plan, item, &mut budget)?;
        }
        let template = self.template(doc, "new_scene_defaults")?;
        let (defaults, groups) = self.phases(
            &plan,
            template,
            format_args!("new_scene_defaults"),
            "on",
            &mut budget,
        )?;
        budget.charge(groups.before.len() + groups.after_route.len())?;
        plan.new_scene_defaults = defaults;
        plan.new_scene_groups = groups;

        let off = self.template(doc, "all_off")?;
        let (phases, _) = self.phases(&plan, off, format_args!("all_off"), "off", &mut budget)?;
        let mut resolved = vec![Scene {
            id: "off".into(),
            label: "Off".into(),
            phases,
        }];

        let scenes = doc
            .get("scenes")
            .ok_or_else(|| self.invalid(format_args!("Missing scenes.")))?;
        if scenes.kind() != Kind::Array || !(1..=4).contains(&scenes.count()) {
            return Err(self.invalid(format_args!("Expected one to four scenes.")));
        }
        for scene in scenes.elements() {
            let key = scene
                .get("id")
                .and_then(Value::text)
                .filter(|k| id(k))
                .ok_or_else(|| self.invalid(format_args!("Invalid ID at scenes")))?;
            if resolved.iter().any(|s| s.id == key) {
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
            let label = self.label(scene, "scenes", key)?;
            let (phases, _) = self.phases(
                &plan,
                Some(scene),
                format_args!("scenes.{key}"),
                receiver,
                &mut budget,
            )?;
            resolved.push(Scene {
                id: key.into(),
                label: label.into(),
                phases,
            });
        }
        Ok(Resolved {
            plan,
            scenes: resolved,
        })
    }
}
