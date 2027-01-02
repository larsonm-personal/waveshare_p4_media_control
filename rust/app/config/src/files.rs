//! The USB drive, local edits, restore and Webmin share one publication
//! model. A proposal owns its model, exact base and changed public files.
use super::{
    Button, Config, IrSource, Pages, Shortcut, local,
    pages::keyboard_mode,
    settings, shortcuts,
    validation::*,
    wheel::{merge, remove},
};
use crate::prelude::*;
use puck_dial::model::{Bindings, Face, Settings};
use puck_policy::documents::{
    self as doc, Export, FILES, Location, MAX_FILE, MAX_RECORD, Section, Writer,
};
use std::sync::{Arc, OnceLock};

pub const SOURCES: [&str; doc::FILE_COUNT] =
    include!(concat!(env!("OUT_DIR"), "/wheel_sources.rs"));

pub fn example(file: &doc::File) -> String {
    format!("{}.template.jsonc", file.name.trim_end_matches(".jsonc"))
}
pub fn split(mut wheel: Json) -> Json {
    let mut parts = Json::object();
    for k in ["display", "pages", "scenes"] {
        parts[k] = remove(&mut wheel, k).unwrap_or_default();
    }
    parts["room"] = wheel;
    parts
}
fn output(wheel: &Json, export: Export) -> Result<Vec<String>> {
    let raw = wheel.to_string();
    if raw.len() > MAX_RECORD {
        return Err("Wheel too large.".into());
    }
    with_value(raw.as_bytes(), false, |v| {
        let mut bytes = vec![0; MAX_FILE];
        let mut writer = Writer::new(&mut bytes);
        let r = writer.files(v, export);
        validate(&writer, r)
    })
}
fn check_public(model: &Config) -> Result<()> {
    check_buttons(&model.pages)
}
pub fn render(wheel: &Json, templates: bool) -> Result<Vec<String>> {
    output(
        wheel,
        if templates {
            Export::Templates
        } else {
            Export::Current
        },
    )
}
pub fn assemble(files: &[impl AsRef<str>]) -> Result<Json> {
    if files.len() != FILES.len() {
        return Err("Missing wheel files".into());
    }
    let mut parts = Json::object();
    let mut menus = Vec::new();
    for (file, raw) in FILES.iter().zip(files) {
        let raw = raw.as_ref();
        if raw.len() > MAX_FILE {
            return Err("Settings file too large.".into());
        }
        let invalid = || format!("Invalid JSON in {}", file.name);
        let value = with_value(raw.as_bytes(), true, |value| {
            json_values::owned(value).ok_or_else(invalid)
        })
        .map_err(|_| invalid())?;
        match file.location {
            Location::Menu => {
                if value["source"] != file.key {
                    return Err(invalid());
                }
                menus.push(value);
            }
            Location::Page => parts["pages"][file.key] = value,
            Location::Root => parts[file.key] = value,
        }
    }
    parts["pages"]["menus"] = Json::Array(menus);
    let mut doc = remove(&mut parts, "room").ok_or("Missing room")?;
    check(Section::Room, &doc)?;
    check(Section::Display, &parts["display"])?;
    for (name, value) in parts.as_object_mut().map(mem::take).unwrap_or_default() {
        doc[name] = value;
    }
    Ok(doc)
}
pub fn factory() -> &'static Installed {
    static FACTORY: OnceLock<Installed> = OnceLock::new();
    FACTORY.get_or_init(|| Installed::read(&SOURCES).expect("validated factory wheel"))
}
/// Use the factory controls with a caller's own brightness and theme.
pub fn factory_pages() -> Arc<Bindings> {
    Arc::clone(&factory().model.pages.bindings)
}

/// The initial page and display settings for factory-configured observers.
pub fn factory_face() -> Face {
    let config = &factory().model;
    let mut face = Face {
        settings: config.policy,
        ..Face::default()
    };
    config.pages.install(&mut face, "");
    face
}

fn current(base: u64, expected: u64) -> Result<()> {
    if base != expected {
        Err("The settings have changed.".into())
    } else {
        Ok(())
    }
}
pub fn replace(wheel: &Json, section: &str, input: &str, base: u64, expected: u64) -> Result<Json> {
    current(base, expected)?;
    let part = doc::EDITABLE
        .iter()
        .find(|(s, _)| *s == section)
        .ok_or("Unknown settings section")?
        .1;
    // A pages draft combines the individual page files. Each of the
    // other sections maps to exactly one file on the USB drive.
    let limit = if part == Section::Pages {
        MAX_RECORD
    } else {
        MAX_FILE
    };
    if input.len() > limit {
        return Err("Settings file too large.".into());
    }
    let value = local(input, true).map_err(|_| "Invalid JSON in Webmin draft")?;
    resolve(wheel, |writer, base| writer.whole(base))?;
    if matches!(part, Section::Room | Section::Display) {
        check(part, &value)?;
    }

    // A replacement owns the edited values. Only copy unchanged sections.
    // In particular, omitted room properties must disappear completely.
    let mut next = if part == Section::Room {
        value
    } else {
        let mut next = Json::object();
        next[section] = value;
        next
    };
    for (name, old) in wheel.fields() {
        let replaced = if part == Section::Room {
            doc::ROOM.contains(&name)
        } else {
            name == section
        };
        if !replaced {
            next[name] = old.clone();
        }
    }
    if next.to_string().len() > MAX_RECORD {
        return Err("Settings file too large.".into());
    }
    Ok(next)
}
pub fn changes(old: &Json, next: &Json, base: u64, expected: u64) -> Result<String> {
    current(base, expected)?;
    inspect(old, |base| {
        let names = resolve(next, |writer, edit| writer.changed_sections(base, edit))?;
        Ok(names.join(", "))
    })
}
#[derive(Default, Clone)]
pub struct LocalEdit {
    pub display: Option<Settings>,
    pub shortcuts: Option<Arc<[Shortcut]>>,
    pub follow: Option<bool>,
}
impl LocalEdit {
    pub fn pages(&self) -> bool {
        self.shortcuts.is_some() || self.follow.is_some()
    }
    pub fn needs_settings(&self) -> bool {
        self.display.is_some() || self.shortcuts.is_some()
    }
}
#[derive(Clone, Debug)]
pub struct Installed {
    pub wheel: Arc<Json>,
    pub model: Arc<Config>,
}
impl Installed {
    pub fn read(files: &[impl AsRef<str>]) -> Result<Self> {
        Self::new(&assemble(files)?)
    }
    pub fn new(wheel: &Json) -> Result<Self> {
        let (wheel, model) = Config::normalize(wheel)?;
        check_public(&model)?;
        output(&wheel, Export::Verify)?;
        Ok(Self {
            wheel: Arc::new(wheel),
            model,
        })
    }
    pub fn with_section(
        &self,
        section: &str,
        input: &str,
        base: u64,
        expected: u64,
    ) -> Result<Self> {
        Self::new(&replace(&self.wheel, section, input, base, expected)?)
    }
    fn proposed_pages(&self, input: &str, base: u64, expected: u64) -> Result<(Json, Pages)> {
        let mut next = replace(&self.wheel, "pages", input, base, expected)?;
        let pages = self.model.read_pages(&next["pages"])?;
        next["pages"] = pages.write();
        Ok((next, pages))
    }
    pub fn preview_pages(&self, input: &str, base: u64, expected: u64) -> Result<Pages> {
        let (next, pages) = self.proposed_pages(input, base, expected)?;
        check_buttons(&pages)?;
        output(&next, Export::Verify)?;
        Ok(pages)
    }
}
fn check_buttons(pages: &Pages) -> Result<()> {
    if pages
        .buttons
        .iter()
        .chain(pages.by_scene.values().flat_map(|row| row.ring.values()))
        .any(|b| {
            matches!(
                b,
                Button::Ir {
                    source: IrSource::Signal { .. },
                    ..
                }
            )
        })
    {
        return Err("Keep private IR captures off USB.".into());
    }
    Ok(())
}
pub struct Edit {
    previous: Arc<Json>,
    pub next: Installed,
    pub writes: BTreeMap<&'static str, String>,
    pub reload: bool,
}
impl Edit {
    pub fn matches(&self, current: &Json) -> bool {
        *self.previous == *current
    }
    pub fn new(source: &Installed, wheel: &Json) -> Result<Self> {
        check(Section::Wheel, wheel)?;
        let (wheel, model) = Config::normalize(wheel)?;
        Self::collect(source, wheel, model, false)
    }
    fn collect(
        source: &Installed,
        wheel: Json,
        model: Arc<Config>,
        only_display: bool,
    ) -> Result<Self> {
        check_public(&model)?;
        let previous = if only_display {
            // Check the scope on the owned values before omitting the
            // old room, scenes and pages from the bounded parser.
            let old = source.wheel.as_object().ok_or("Invalid wheel")?;
            let new = wheel.as_object().ok_or("Invalid wheel")?;
            if old.len() != new.len()
                || old
                    .iter()
                    .any(|(key, value)| key != "display" && new.get(key) != Some(value))
            {
                return Err("Unexpected display edit".into());
            }
            &source.wheel["display"]
        } else {
            source.wheel.as_ref()
        };
        let (writes, reload) = inspect(previous, |base| {
            inspect(&wheel, |next| {
                let mut scratch = vec![0; MAX_FILE];
                let mut writer = Writer::new(&mut scratch);
                let result = if only_display {
                    writer.display_update(base, next)
                } else {
                    writer.publication(base, next)
                };
                let plan = validate(&writer, result)?;
                let result = writer.updates(&plan);
                let writes = validate(&writer, result)?;
                Ok((writes, plan.reload))
            })
        })?;
        Ok(Self {
            previous: source.wheel.clone(),
            next: Installed {
                wheel: Arc::new(wheel),
                model,
            },
            writes,
            reload,
        })
    }
    pub fn pages(source: &Installed, input: &str, base: u64, expected: u64) -> Result<Self> {
        let (next, pages) = source.proposed_pages(input, base, expected)?;
        let mut cfg = source.model.clone();
        Arc::make_mut(&mut cfg).pages = pages;
        Self::collect(source, next, cfg, false)
    }
    pub fn local(source: &Installed, edits: &LocalEdit) -> Result<Self> {
        if edits.display.is_none() && !edits.pages() {
            return Err("Missing local edit".into());
        }
        let mut next = (*source.wheel).clone();
        let mut cfg = source.model.clone();
        let model = Arc::make_mut(&mut cfg);
        if let Some(s) = edits.display {
            merge(&mut next["display"], settings::write(&s));
            model.policy = settings::display(&next["display"], true)?;
        }
        if edits.pages() {
            if let Some(follow) = edits.follow {
                next["pages"]["keypad"]["keyboard"] = keyboard_mode(follow).into();
            }
            if let Some(list) = &edits.shortcuts {
                next["pages"]["shortcuts"] = shortcuts(list);
            }
            model.pages = model.read_pages(&next["pages"])?;
            next["pages"] = model.pages.write();
        }
        Self::collect(source, next, cfg, !edits.pages())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_only_publication_must_not_hide_a_second_change() {
        let source = factory();
        let mut wheel = (*source.wheel).clone();
        wheel["display"]["dark_after_seconds"] = json!(120);
        wheel["pages"]["home"]["center"] = json!("pause");
        let error = Edit::collect(source, wheel, source.model.clone(), true);
        assert_eq!(error.err().as_deref(), Some("Unexpected display edit"));
    }

    #[test]
    fn factory_round_trip() {
        let installed = Installed::read(&SOURCES).unwrap();
        let public = render(&installed.wheel, false).unwrap();
        let restored = Installed::read(&public).unwrap();
        assert_eq!(installed.wheel, restored.wheel);
        assert_eq!(installed.model.pages, restored.model.pages);
        assert_eq!(installed.model.initial, 2);
        assert_eq!(installed.model.targets[2].input, "Media Player");
        assert_eq!(installed.model.targets[2].switches.after_route.len(), 2);
        assert!(installed.model.switches().iter().all(|s| s.guarded));
        let proposal = Edit::new(&installed, &restored.wheel).unwrap();
        assert!(proposal.writes.is_empty() && !proposal.reload);
        assert!(
            changes(&installed.wheel, &restored.wheel, 7, 7)
                .unwrap()
                .is_empty()
        );
        let mut file = installed.model.policy;
        file.elapsed = !file.elapsed;
        let edit = Edit::local(
            &installed,
            &LocalEdit {
                display: Some(file),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(edit.matches(&installed.wheel) && !edit.reload);
        assert_eq!(
            edit.writes.keys().copied().collect::<Vec<_>>(),
            ["display.jsonc"]
        );
        assert_eq!(
            changes(&installed.wheel, &edit.next.wheel, 7, 7).unwrap(),
            "display"
        );
        assert!(Edit::pages(&installed, "{}", 1, 2).is_err());
        assert!(edit.next.model.policy.elapsed);
    }
}
