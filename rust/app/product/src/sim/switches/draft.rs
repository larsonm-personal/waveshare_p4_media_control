//! A new scene always has a valid receiver-on source. Switching sources
//! changes the copied settings and preserves the user's group edits.
use crate::{
    config::{
        Config, SceneTarget,
        roles::{GroupRefs, Phase, PhaseError},
    },
    prelude::*,
};
use puck_policy::model::Row;

#[derive(Clone)]
pub struct Draft {
    pub(super) source: usize,
    pub id: String,
    pub label: String,
    refs: GroupRefs,
}
impl Draft {
    pub fn new(cfg: &Config, index: usize) -> Option<Self> {
        let (id, label) = cfg.draft_identity(index)?;
        Some(Self {
            source: index,
            id,
            label,
            refs: cfg.plan.new_scene_groups.clone(),
        })
    }

    pub fn choose(&mut self, cfg: &Config, index: usize) -> bool {
        let Some((id, label)) = cfg.draft_identity(index) else {
            return false;
        };
        self.id = id;
        self.source = index;
        self.label = label;
        true
    }

    pub fn groups(&self, phase: Phase) -> &[usize] {
        match phase {
            Phase::Before => &self.refs.before,
            Phase::AfterRoute => &self.refs.after_route,
        }
    }

    fn allowed(
        &self,
        cfg: &Config,
        phase: Phase,
        index: usize,
    ) -> std::result::Result<(), PhaseError> {
        let mut groups = self.groups(phase).to_vec();
        groups.push(index);
        cfg.plan.expand(&groups, phase).map(|_| ())
    }

    pub fn toggle(&mut self, cfg: &Config, phase: Phase, index: usize) -> bool {
        let position = self.groups(phase).iter().position(|&v| v == index);
        if position.is_none() && self.allowed(cfg, phase, index).is_err() {
            return false;
        }
        let groups = match phase {
            Phase::Before => &mut self.refs.before,
            Phase::AfterRoute => &mut self.refs.after_route,
        };
        if let Some(i) = position {
            groups.remove(i);
        } else {
            groups.push(index);
        }
        true
    }

    pub fn json(&self, cfg: &Config) -> Option<Json> {
        let mut scene = cfg.draft_source(self.source)?.clone();
        scene.set("id", self.id.as_str());
        scene.set("label", self.label.as_str());
        for (name, phase) in [
            ("before", Phase::Before),
            ("after_route", Phase::AfterRoute),
        ] {
            let groups = self.groups(phase);
            let mut names = Vec::with_capacity(groups.len());
            for &i in groups {
                names.push(Json::from(cfg.plan.groups.get(i)?.id.as_str()));
            }
            scene[name] = Json::Array(names);
        }
        Some(scene)
    }

    pub fn target(&self, cfg: &Config) -> Option<SceneTarget> {
        let mut t = cfg.targets.get(self.source)?.clone();
        t.id.clone_from(&self.id);
        t.label.clone_from(&self.label);
        t.switches.before = cfg.plan.expand(&self.refs.before, Phase::Before).ok()?;
        t.switches.after_route = cfg
            .plan
            .expand(&self.refs.after_route, Phase::AfterRoute)
            .ok()?;
        Some(t)
    }

    pub(super) fn selected(&self, cfg: &Config, phase: Phase) -> String {
        match self.groups(phase) {
            [] => "None".into(),
            [i] => cfg.plan.groups[*i].label.clone(),
            refs => format!("{} sub-scenes", refs.len()),
        }
    }

    pub(super) fn option(&self, cfg: &Config, phase: Phase, index: usize) -> Row {
        let name = &cfg.plan.groups[index].label;
        if self.groups(phase).contains(&index) {
            return Row::new(name, "Selected  /  Tap to remove", true);
        }
        let note = match self.allowed(cfg, phase, index) {
            Ok(()) => return Row::new(name, "Tap to add", true),
            Err(PhaseError::Delayed(_)) => "Needs receiver on after routing",
            Err(PhaseError::Guarded(_)) => "Blocked by receiver guard",
            Err(_) => "Conflicts with selection",
        };
        Row::new(name, note, false)
    }
}

// A monitor reads one ASCII JSON object per serial line. Only this
// transport needs UTF-16 escapes. The file writer receives the object.
pub fn monitor_line(scene: &Json) -> String {
    use std::fmt::Write;
    let json = scene.to_string();
    if json.is_ascii() {
        return json;
    }
    let mut line = String::with_capacity(json.len());
    for ch in json.chars() {
        if ch.is_ascii() {
            line.push(ch);
        } else {
            for word in ch.encode_utf16(&mut [0; 2]) {
                write!(line, "\\u{word:04x}").expect("writing to String");
            }
        }
    }
    line
}
