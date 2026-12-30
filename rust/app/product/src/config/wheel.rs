use super::{
    AudioTargets, CodecRule, Pages,
    buttons::private_signals,
    roles::{self, Phases, Plan},
    settings,
    validation::*,
};
use crate::prelude::*;
use avr_control::Input;
use puck_policy::{
    documents::{self as doc, Section},
    model::{Scene, Settings},
    routing::{Entry, Routes},
    scene::Power,
};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneTarget {
    pub id: String,
    pub label: String,
    pub receiver: Power,
    pub tv: Power,
    pub input: String,
    pub tv_input: String,
    pub playback: Scene,
    pub audio: AudioTargets,
    pub codec: Option<CodecRule>,
    pub switches: Phases,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SwitchLink {
    #[default]
    Unlinked,
    Linked,
    Invalid,
}
#[derive(Clone, Debug)]
pub struct Config {
    pub plan: Plan,
    pub targets: Vec<SceneTarget>,
    pub initial: usize,
    pub policy: Settings,
    pub pages: Pages,
    pub timeout: u64,
    pub max_attempts: u32,
    pub min_db: f64,
    pub max_db: f64,
    pub ceiling: Option<f64>,
    pub linked_tv: bool,
    pub switch_links: Vec<SwitchLink>,
    // Only demo builds support resaving a scene with edited switch groups.
    // Keep the full authored source, including fields the device expands.
    draft_sources: Vec<Option<Arc<Json>>>,
}
pub fn select(input: &Json, names: &[&str]) -> Json {
    let mut out = Json::object();
    for &name in names {
        if let Some(value) = input.get(name) {
            out[name] = value.clone();
        }
    }
    out
}
pub fn remove(input: &mut Json, name: &str) -> Option<Json> {
    input.as_object_mut()?.remove(name)
}
pub fn merge(input: &mut Json, edits: Json) {
    match (input, edits) {
        (Json::Object(dest), Json::Object(src)) => {
            for (key, value) in src {
                if let Some(prior) = dest.get_mut(&key) {
                    merge(prior, value);
                } else {
                    dest.insert(key, value);
                }
            }
        }
        (dest, value) => *dest = value,
    }
}
fn scene_document(input: &Json) -> Result<Json> {
    if input.contains("subwoofers") {
        return Err("Version 4 uses named switches.".into());
    }
    let mut plan = select(input, doc::PLAN);
    if let Some(value) = input.get("properties") {
        plan["properties"] = value.clone();
    }
    Ok(plan)
}

pub use super::properties::{SceneCheck, expand, scene_fields};

pub fn route_key(input: &str) -> &str {
    Input::from_source(input).map_or(input, |id| id.label())
}
impl SceneTarget {
    pub fn route(&self) -> Entry<'_> {
        Entry {
            input: route_key(&self.input),
            port: &self.tv_input,
            player: self.playback,
        }
    }
}
impl Config {
    pub fn routes(&self) -> Routes {
        Routes::new(self.targets.iter().map(SceneTarget::route))
    }
    pub fn scene_id(&self, index: Option<usize>) -> &str {
        index
            .and_then(|i| self.targets.get(i))
            .map_or("", |t| &t.id)
    }
    pub fn switches(&self) -> &[roles::Switch] {
        &self.plan.roles.switches
    }
    pub fn scene_index(&self, id: &str) -> Option<usize> {
        self.targets.iter().position(|v| v.id == id)
    }
    pub fn read_pages(&self, doc: &Json) -> Result<Pages> {
        let ids = self
            .targets
            .iter()
            .skip(1)
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>();
        Pages::read(doc, &ids, Some(&self.plan.roles))
    }
    pub fn parse(input: &Json) -> Result<Self> {
        let mut cfg = Self::read(input)?;
        cfg.remember_sources(input);
        Ok(cfg)
    }

    fn read(input: &Json) -> Result<Self> {
        settings::remotes(input)?;
        let empty = Json::object();
        let policy = settings::display(input.get("display").unwrap_or(&empty), true)?;
        let demo = input.get("demo").unwrap_or(&empty);
        if !demo.is_object() {
            return Err("Expected an object at demo.".into());
        }
        if demo.contains("targets") || demo.contains("inputs") {
            return Err("Use scenes for both tile order and targets.".into());
        }
        let mut limits = select(input, &["version", "scene_worker", "volume_ceiling_db"]);
        if let Some(volume) = demo.get("volume") {
            limits["demo"]["volume"] = volume.clone();
        }
        check(Section::Limits, &limits)?;
        let worker = &limits["scene_worker"];
        let volume = &demo["volume"];
        if !input.contains("display")
            && !input.contains("demo")
            && input.fields().any(|(key, _)| {
                !doc::ROOM.contains(&key)
                    && !matches!(key, "scenes" | "pages" | "denon" | "home_assistant")
            })
        {
            return Err("Unknown field at wheel".into());
        }
        let mut public = scene_document(input)?;
        let checks = expand(&mut public)?;
        let roles::Resolved { plan, scenes } = roles::read(&public)?;
        let ids = scenes
            .iter()
            .skip(1)
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>();
        let pages = match input.get("pages") {
            Some(p) => Pages::read(p, &ids, Some(&plan.roles))?,
            None => Pages::default(),
        };
        let mut request = select(&public, &["scenes"]);
        if let Some(initial) = demo.get("initial_scene") {
            request["initial"] = initial.clone();
        }
        let goals = resolve(&request, |writer, value| writer.scene_targets(value))?;
        let mut targets = scenes
            .into_iter()
            .map(|scene| SceneTarget {
                id: scene.id,
                label: scene.label,
                switches: scene.phases,
                ..Default::default()
            })
            .collect::<Vec<_>>();
        targets[0].receiver = Power::Off;
        targets[0].tv = Power::Off;
        let mut initial = 0;
        for (i, (goal, check)) in goals.into_iter().zip(checks).enumerate() {
            if goal.initial {
                initial = i + 1;
            }
            let t = &mut targets[i + 1];
            let item = &public["scenes"][i];
            t.tv_input = check.tv_input;
            t.codec = check.rule;
            t.receiver = goal.receiver;
            t.tv = goal.tv;
            t.playback = goal.playback;
            let raw = item["input"].text();
            t.input = route_key(raw).into();
            t.audio = AudioTargets::read(i, &item["audio"])?;
        }
        Ok(Self {
            plan,
            targets,
            initial,
            policy,
            pages,
            timeout: worker["timeout_ms"].as_u64().unwrap_or(4000),
            max_attempts: worker["max_attempts"].as_u64().unwrap_or(3) as u32,
            min_db: volume["min_db"].as_f64().unwrap_or(-80.0),
            max_db: volume["max_db"].as_f64().unwrap_or(0.0),
            ceiling: limits["volume_ceiling_db"].as_f64(),
            linked_tv: false,
            switch_links: Vec::new(),
            draft_sources: Vec::new(),
        })
    }

    fn remember_sources(&mut self, wheel: &Json) {
        if !cfg!(any(
            not(target_os = "espidf"),
            feature = "demo",
            feature = "ota",
            feature = "ram-room"
        )) {
            return;
        }
        // Slot zero is the off scene. It can never be a draft source.
        self.draft_sources.reserve(self.targets.len());
        self.draft_sources.push(None);
        for (scene, target) in wheel["scenes"]
            .entries()
            .iter()
            .zip(self.targets.iter().skip(1))
        {
            let source = (target.receiver == Power::On).then(|| Arc::new(scene.clone()));
            self.draft_sources.push(source);
        }
    }

    pub fn draft_source(&self, index: usize) -> Option<&Json> {
        self.draft_sources.get(index)?.as_deref()
    }

    pub fn draft_identity(&self, index: usize) -> Option<(String, String)> {
        self.draft_source(index)?;
        let t = self.targets.get(index)?;
        let mut id = "draft".to_string();
        let mut n = 2;
        while self.scene_index(&id).is_some() {
            id = format!("draft_{n}");
            n += 1;
        }
        let label = if t.label.len() <= 58 {
            format!("{} draft", t.label)
        } else {
            "Scene draft".into()
        };
        Some((id, label))
    }
    pub fn normalize(input: &Json) -> Result<(Json, Arc<Self>)> {
        let mut cfg = Self::read(input)?;
        let mut out = scene_document(input)?;
        for k in ["remotes", "roku_ir"] {
            if let Some(v) = input.get(k) {
                out[k] = v.clone();
            }
        }
        out["display"] = settings::write(&cfg.policy);
        out["display"]["theme"] = settings::theme(cfg.policy.theme);
        out["pages"] = cfg.pages.write();
        out["scene_worker"] = json!({"timeout_ms":cfg.timeout,"max_attempts":cfg.max_attempts});
        out["volume_ceiling_db"] = json!(cfg.ceiling);
        out["demo"] = json!({"initial_scene":cfg.targets[cfg.initial].id,"volume":{"min_db":cfg.min_db,"max_db":cfg.max_db}});
        for (i, t) in cfg.targets.iter().enumerate().skip(1) {
            let item = &mut out["scenes"][i - 1];
            item.set("playback", t.playback.playback());
            if item.contains("input") {
                item.set("input", t.input.as_str());
            }
            if item["audio"].as_object().is_some_and(|m| m.is_empty()) {
                remove(item, "audio");
            }
        }
        cfg.remember_sources(&out);
        Ok((out, Arc::new(cfg)))
    }
}
pub fn shareable(input: &Json) -> Result<Json> {
    let (mut wheel, _) = Config::normalize(input)?;
    wheel["volume_ceiling_db"] = Json::Null;
    remove(&mut wheel, "roku_ir");
    private_signals(&mut wheel["pages"]["home"], true);
    let mut aliases = BTreeMap::new();
    for scene in wheel["scenes"].as_array_mut().unwrap() {
        let Some(value) = scene.get_mut("input") else {
            continue;
        };
        if Input::from_source(value.text()).is_none() {
            let n = aliases.len() + 1;
            let name = aliases
                .entry(value.string())
                .or_insert_with(|| format!("Custom input {n}"));
            *value = name.as_str().into();
        }
    }
    check(Section::Wheel, &wheel)?;
    Ok(wheel)
}
pub fn replace_scenes(mut local: Json, settings: &Json) -> Result<Json> {
    for name in doc::PLAN
        .iter()
        .copied()
        .chain(["properties", "remotes", "roku_ir", "pages"])
    {
        remove(&mut local, name);
    }
    if let Some(display) = local.get_mut("display") {
        remove(display, "theme");
    }
    if let Some(demo) = local.get_mut("demo") {
        remove(demo, "volume");
    }
    merge(&mut local, Config::normalize(settings)?.0);
    Ok(local)
}
