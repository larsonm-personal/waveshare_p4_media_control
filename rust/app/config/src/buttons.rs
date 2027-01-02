use crate::prelude::*;
use avr_control::Compression;
use ir_records::{CatalogRef, Hertz, MAX_TIMINGS, MIN_TIMINGS, Waveform};
use puck_dial::model::*;
use puck_policy::documents::{self as doc, Binding};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IrSource {
    Catalog {
        revision: String,
        profile: String,
        button: String,
    },
    Signal {
        carrier_hz: i32,
        timings_us: Vec<i32>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Equipment {
    Accessory { target: String, on: bool },
    Lighting(String),
    Choose,
    Compression(Compression),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Button {
    Key(Key),
    Scene { id: String, key: Key },
    Handset { role: &'static str, button: String },
    Ir { label: String, source: IrSource },
    Device { label: String, command: Equipment },
}
impl Default for Button {
    fn default() -> Self {
        Self::Key(Key::None)
    }
}

/// Read the same signed timing list in Home shortcuts and the desktop picker.
/// Limit the allocation before converting any values from JSON.
pub fn ir_timings(value: &Json) -> std::result::Result<Vec<i32>, ir_records::Error> {
    use ir_records::Error;
    let times = value.entries();
    if !(MIN_TIMINGS..=MAX_TIMINGS).contains(&times.len()) {
        return Err(Error::Count);
    }
    let mut raw = Vec::with_capacity(times.len());
    for value in times {
        let t = value
            .as_i64()
            .and_then(|t| i32::try_from(t).ok())
            .ok_or(Error::Pulse)?;
        raw.push(t);
    }
    let waveform = Waveform::new(&raw, times.len())?;
    raw.truncate(waveform.timings_us().len());
    Ok(raw)
}

fn ir_source(value: &Json, path: &str) -> Result<IrSource> {
    let valid_label = value["label"].as_str().is_some_and(|s| {
        s.len() <= 64 && !s.trim_matches(' ').is_empty() && !s.bytes().any(|b| b.is_ascii_control())
    });
    let ir = &value["ir"];
    if value.as_object().map_or(0, |m| m.len()) != 2 || !valid_label || !ir.is_object() {
        return Err(format!("Expected a label and an IR source at {path}"));
    }
    let count = ir.fields().count();
    if count == 2 && ir.contains("carrier_hz") && ir.contains("timings_us") {
        let carrier = ir["carrier_hz"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .and_then(|hz| Hertz::new(hz).ok())
            .ok_or_else(|| format!("Invalid IR carrier at {path}.ir"))?;
        let timings_us = ir_timings(&ir["timings_us"]).map_err(|e| match e {
            ir_records::Error::Count => format!("Invalid timing count at {path}.ir"),
            ir_records::Error::Duration => format!("IR frame exceeds one second at {path}.ir"),
            _ => format!("Expected alternating IR marks and spaces at {path}.ir"),
        })?;
        return Ok(IrSource::Signal {
            carrier_hz: carrier.get() as i32,
            timings_us,
        });
    }
    if count == 4 && ir["database"] == "OpenInfrared" {
        let source = CatalogRef::new(
            ir["revision"].text(),
            ir["profile"].text(),
            ir["button"].text(),
        )
        .map_err(|_| format!("Invalid OpenInfrared reference at {path}.ir"))?;
        return Ok(IrSource::Catalog {
            revision: source.revision().into(),
            profile: source.profile().into(),
            button: source.key().into(),
        });
    }
    Err(format!(
        "Expected one OpenInfrared reference or one embedded frame at {path}.ir"
    ))
}
pub fn private_signals(home: &mut Json, hide: bool) {
    let scan = |row: &mut Json| {
        if let Some(fields) = row.as_object_mut() {
            for action in fields.values_mut() {
                if action["ir"].contains("timings_us") {
                    if hide {
                        *action = "none".into();
                    } else {
                        action["ir"] = json!({"timings_us":null});
                    }
                }
            }
        }
    };
    scan(home);
    if let Some(scenes) = home.get_mut("by_scene").and_then(Json::as_object_mut) {
        for row in scenes.values_mut() {
            scan(row);
        }
    }
}
pub fn key_name(key: Key) -> &'static str {
    key.name().unwrap_or("")
}
pub fn write_key(key: Key) -> Json {
    if let Some(i) = key.handset_slot() {
        return json!({"action":"handset.open","role":HANDSET_ROLES[i]});
    }
    if let Some(&(page, _)) = doc::DEST.iter().find(|(_, k)| *k == key) {
        return json!({"action":"page.open","page":page});
    }
    let word = key_name(key);
    if doc::COMMANDS.iter().any(|&(_, k)| k == key) {
        json!({"action":word})
    } else {
        word.into()
    }
}
pub fn scene_action(id: &str) -> Json {
    json!({"action":"scene.select","scene":id})
}
impl Equipment {
    pub fn caption(&self) -> String {
        match self {
            Self::Accessory { target, on } => {
                format!("{target} {}", if *on { "On" } else { "Off" })
            }
            Self::Lighting(target) => target.clone(),
            Self::Choose => "DRC".into(),
            Self::Compression(level) => level.label().to_owned(),
        }
    }
    pub fn write(&self) -> Json {
        match self {
            Self::Accessory { target, on } => {
                json!({"device":"home_assistant","action":"switch","target":target,"value":if *on{"on"}else{"off"}})
            }
            Self::Lighting(target) => {
                json!({"device":"home_assistant","action":"activate_scene","target":target})
            }
            Self::Choose => json!({"device":"denon","action":"compression","choose":true}),
            Self::Compression(level) => {
                json!({"device":"denon","action":"compression","value":doc::LEVELS[*level as usize]})
            }
        }
    }
}
impl Button {
    pub fn from_binding(value: &Json, ids: &[&str], b: Binding, path: &str) -> Result<Self> {
        let device = |command| Self::Device {
            label: value["label"].string(),
            command,
        };
        Ok(match b {
            Binding::Key(k) => Self::Key(k),
            Binding::Scene(i) => Self::Scene {
                id: ids[i].into(),
                key: SCENE_KEYS[i],
            },
            Binding::Handset(i) => Self::Handset {
                role: HANDSET_ROLES[i],
                button: value["button"].string(),
            },
            Binding::Ir => Self::Ir {
                label: value["label"].string(),
                source: ir_source(value, path)?,
            },
            Binding::Light => device(Equipment::Lighting(value["target"].string())),
            Binding::Switch(on) => device(Equipment::Accessory {
                target: value["target"].string(),
                on,
            }),
            Binding::Choose => device(Equipment::Choose),
            Binding::Compression(i) => device(Equipment::Compression(Compression::ALL[i])),
        })
    }
    pub fn key(&self, index: usize) -> Key {
        match self {
            Self::Key(k) | Self::Scene { key: k, .. } => *k,
            Self::Ir { .. } => IR_KEYS[index],
            _ => EQUIPMENT_KEYS[index],
        }
    }
    pub fn caption(&self) -> String {
        match self {
            Self::Device { label, command } if label.is_empty() => command.caption(),
            Self::Device { label, .. } | Self::Ir { label, .. } => label.clone(),
            Self::Handset { button, .. } => button.clone(),
            _ => String::new(),
        }
    }
    pub fn apply(&self, ring: &mut Ring, index: usize) {
        ring.ring[index] = self.key(index);
        ring.labels[index] = self.caption();
    }
    pub fn describe(&self) -> String {
        match self {
            Self::Ir { label, .. } => format!("IR {label}"),
            Self::Handset { role, button } => format!("{role} / {button}"),
            Self::Scene { id, .. } => format!("Scene {id}"),
            Self::Device { .. } => self.caption(),
            Self::Key(k) => match k {
                Key::Favorites => "Favorites",
                Key::Home => "Puck Home",
                Key::NavHome => "Player Home",
                Key::NavBack => "Player Back",
                Key::PageBack => "Back on puck",
                _ => key_name(*k),
            }
            .into(),
        }
    }
    pub fn write(&self) -> Json {
        match self {
            Self::Key(k) => write_key(*k),
            Self::Scene { id, .. } => scene_action(id),
            Self::Handset { role, button } => {
                json!({"action":"handset.press","role":role,"button":button})
            }
            Self::Device { label, command } => {
                let mut v = command.write();
                if !label.is_empty() {
                    v.set("label", label.as_str());
                }
                v
            }
            Self::Ir { label, source } => {
                let ir = match source {
                    IrSource::Signal {
                        carrier_hz,
                        timings_us,
                    } => json!({"carrier_hz":carrier_hz,"timings_us":timings_us}),
                    IrSource::Catalog {
                        revision,
                        profile,
                        button,
                    } => {
                        json!({"database":"OpenInfrared","revision":revision,"profile":profile,"button":button})
                    }
                };
                // A learned signal can include thousands of timings. Move
                // them into the action without serializing them twice.
                let mut action = json!({ "label": label });
                action["ir"] = ir;
                action
            }
        }
    }
}
pub type Shortcut = puck_policy::shortcuts::Shortcut<Button>;

pub fn shortcuts(items: &[Shortcut]) -> Json {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let modifiers = item.trigger.modifiers;
        let mut names = vec![if modifiers.ctrl() { "ctrl" } else { "alt" }];
        if modifiers.shift() {
            names.push("shift");
        }
        let mut row = json!({ "mods": names, "key": item.trigger.name() });
        row["bind"] = item.bind.write();
        out.push(row);
    }
    Json::Array(out)
}
