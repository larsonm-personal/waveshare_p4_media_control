use json_values::{Json, JsonExt, json};
use puck_config::Result;
use puck_config::{
    self as config, Config,
    files::factory,
    roles, settings,
    validation::check,
    wheel::{SwitchLink, merge, remove, replace_scenes},
};
use puck_dial::model::Settings;
use puck_policy::documents::Section;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const LOCAL: &str = "config.local.json";
pub const PREVIOUS: &str = "config.previous.local.json";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Apply,
    Restore,
    Defaults,
}

pub fn read(path: impl AsRef<Path>) -> Result<Json> {
    let input = fs::read(path).map_err(|_| "Cannot open the requested configuration.")?;
    let value = config::local(input, true)?;
    if !value.is_object() {
        return Err("Expected a JSON object.".into());
    }
    Ok(value)
}
fn version(doc: &Json) -> Result<()> {
    if doc.contains("version") {
        check(Section::Limits, &json!({"version":doc["version"]}))?;
    }
    Ok(())
}
pub fn wheel(path: impl AsRef<Path>) -> Result<Json> {
    let path = path.as_ref();
    if !path.exists() {
        return Ok((*factory().wheel).clone());
    }
    let doc = read(path)?;
    if doc.contains("demo") || doc.contains("scenes") {
        return Ok(doc);
    }
    version(&doc)?;
    let mut value = (*factory().wheel).clone();
    merge(&mut value, doc);
    Ok(value)
}
pub fn prepare(current: &Json, requested: &Json, action: Action) -> Result<(Json, Option<Json>)> {
    version(current)?;
    let mut next = replace_scenes(current.clone(), requested)?;
    let before = if current.contains("demo") || current.contains("scenes") {
        match Config::normalize(current) {
            Ok((doc, _)) => Some(doc),
            Err(e) if action == Action::Apply => return Err(e),
            _ => None,
        }
    } else {
        None
    };
    next["volume_ceiling_db"] = before
        .as_ref()
        .filter(|_| action != Action::Defaults)
        .map(|old| old["volume_ceiling_db"].clone())
        .unwrap_or_default();
    Ok((next, before))
}
fn stage(path: &Path, doc: &Json) -> io::Result<()> {
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    let result = writeln!(out, "{doc:#}").and_then(|_| out.sync_all());
    if result.is_err() {
        drop(out);
        let _ = fs::remove_file(path);
    }
    result
}
pub fn write(folder: &Path, next: &Json, backup: Option<Json>) -> Result<()> {
    let local = folder.join(LOCAL);
    let previous = folder.join(PREVIOUS);
    let pending = folder.join("config.local.json.tmp");
    let recovery = folder.join("config.previous.local.json.tmp");
    let rollback = folder.join("config.rollback.local.json.tmp");
    let (mut copied, mut replaced) = (false, false);
    let mut work: Vec<&Path> = Vec::new();
    let save = (|| -> io::Result<()> {
        if pending.exists() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        work.push(&pending);
        stage(&pending, next)?;
        if let Some(mut prior) = backup {
            prior["volume_ceiling_db"] = Json::Null;
            if recovery.exists() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            work.push(&recovery);
            stage(&recovery, &prior)?;
            if previous.exists() {
                let mut saved = fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&rollback)?;
                work.push(&rollback);
                io::copy(&mut fs::File::open(&previous)?, &mut saved)?;
                saved.sync_all()?;
                copied = true;
            }
            fs::rename(&recovery, &previous)?;
            replaced = true;
        }
        fs::rename(&pending, &local)
    })();
    let mut failed = false;
    if save.is_err() && replaced {
        if copied {
            failed = fs::rename(&rollback, &previous).is_err();
        } else {
            let _ = fs::remove_file(&previous);
        }
    }
    for path in work {
        if !failed || path != rollback {
            let _ = fs::remove_file(path);
        }
    }
    if failed {
        return Err(
            "Save failed. Previous settings remain in config.rollback.local.json.tmp.".into(),
        );
    }
    save.map_err(|_| "Could not save settings. Check folder permissions and open files.".into())
}
pub fn save_draft(folder: &Path, item: &Json) -> io::Result<()> {
    let pending = folder.join("scene-draft.local.json.tmp");
    stage(&pending, item)?;
    let done = fs::rename(&pending, folder.join("scene-draft.local.json"));
    if done.is_err() {
        let _ = fs::remove_file(pending);
    }
    done
}
pub fn update(path: &Path, change: impl FnOnce(&mut Json)) -> Result<()> {
    let mut doc = wheel(path)?;
    let before = Config::normalize(&doc)?.0;
    change(&mut doc);
    if Config::normalize(&doc)?.0 != before {
        write(path.parent().unwrap_or(Path::new("")), &doc, Some(before))?;
    }
    Ok(())
}
pub fn save_display(path: &Path, s: &Settings) -> Result<()> {
    update(path, |doc| merge(&mut doc["display"], settings::write(s)))
}
pub fn restore(path: &Path) -> Result<Json> {
    let current = wheel(path)?;
    let defaults = factory();
    let (next, before) = prepare(&current, &defaults.wheel, Action::Defaults)?;
    if before.as_ref() != Some(&defaults.wheel) {
        write(path.parent().unwrap_or(Path::new("")), &next, before)?;
    }
    Ok(next)
}
pub fn parse(doc: &Json) -> Result<Config> {
    let mut cfg = Config::parse(doc)?;
    if let Some(ha) = doc
        .get("home_assistant")
        .filter(|v| !v.is_object() || v.contains("switches") || v.contains("switch_options"))
    {
        cfg.switch_links = match roles::resolve(cfg.switches(), ha) {
            Ok(links) => links
                .entities
                .iter()
                .map(|id| {
                    if id.is_empty() {
                        SwitchLink::Unlinked
                    } else {
                        SwitchLink::Linked
                    }
                })
                .collect(),
            Err(_) => vec![SwitchLink::Invalid; cfg.switches().len()],
        };
    }
    Ok(cfg)
}
pub struct OutletCatalog {
    pub labels: Vec<String>,
    pub assigned: Vec<Option<usize>>,
    ids: Vec<String>,
    snapshot: Json,
    roles: Vec<roles::Switch>,
    path: PathBuf,
}
impl OutletCatalog {
    pub fn read(doc: &Json, cfg: &Config, path: &Path) -> Result<Self> {
        let ha = &doc["home_assistant"];
        let options = &ha["switch_options"];
        if options.entries().is_empty() {
            return Err("Expected an outlet list.".into());
        }
        let mut ids = Vec::new();
        let mut labels = Vec::new();
        for item in options.entries() {
            let id = item["entity_id"].string();
            let label = item["label"].string();
            if !home_observer::ids::switch(&id) || ids.contains(&id) {
                return Err("Expected distinct Home Assistant switches.".into());
            }
            if label.len() > 64
                || label.trim_matches(' ').is_empty()
                || label.bytes().any(|b| b.is_ascii_control())
            {
                return Err("Expected an outlet label.".into());
            }
            ids.push(id);
            labels.push(label);
        }
        let links = roles::resolve(cfg.switches(), ha)?;
        let mut assigned = Vec::new();
        for id in &links.entities {
            assigned.push(if id.is_empty() {
                None
            } else {
                Some(
                    ids.iter()
                        .position(|i| i == id)
                        .ok_or("A linked outlet is missing from the list.")?,
                )
            });
        }
        Ok(Self {
            labels,
            assigned,
            ids,
            snapshot: options.clone(),
            roles: cfg.switches().to_vec(),
            path: path.into(),
        })
    }
    pub fn save(&mut self, slot: usize, next: Option<usize>) -> Result<()> {
        let mut doc = read(&self.path)?;
        let role = self.roles.get(slot).ok_or("Unknown role")?;
        let ha = doc.get_mut("home_assistant").ok_or("Missing account")?;
        let before = roles::resolve(&self.roles, ha)?;
        let prior = self
            .assigned
            .get(slot)
            .copied()
            .flatten()
            .map_or("", |i| self.ids[i].as_str());
        if ha["switch_options"] != self.snapshot || before.entities[slot] != prior {
            return Err("Outlet assignment changed.".into());
        }
        if let Some(i) = next {
            let id = self.ids.get(i).ok_or("Unknown outlet")?;
            ha["switches"][&role.id] = json!({"entity_id":id});
        } else if let Some(map) = ha.get_mut("switches") {
            remove(map, &role.id);
        }
        roles::resolve(&self.roles, ha)?;
        write(self.path.parent().unwrap_or(Path::new("")), &doc, None)?;
        self.assigned[slot] = next;
        Ok(())
    }
}
