//! Offline IR menus are read locally. Only an explicit Home selection
//! saves a binding, and only learned presses can become private shortcuts.
use super::*;
use puck_config::{Button, IrSource, Pages};
use puck_dial::model::{Face, HOME_SLOTS, ListWindow, Row};
use puck_policy::documents::Binding;
use puck_sim::Browser;
use puck_tools::settings;
use std::{collections::BTreeMap, mem};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
};

#[derive(Default, Clone, serde::Deserialize)]
struct Item {
    title: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    profile: String,
    #[serde(default)]
    items: Vec<Item>,
    offset: Option<u64>,
    #[serde(default)]
    button: String,
}
impl Item {
    fn new(title: impl Into<String>, note: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            note: note.into(),
            ..Default::default()
        }
    }
    fn opens(&self) -> bool {
        self.offset.is_some() || !self.items.is_empty()
    }
    fn load_brand(&self, directory: &Path) -> Option<Self> {
        let mut file = BufReader::new(File::open(directory).ok()?);
        file.seek(SeekFrom::Start(self.offset?)).ok()?;
        let mut line = String::new();
        file.read_line(&mut line).ok()?;
        let item: Item = serde_json::from_str(&line).ok()?;
        (item.title == self.title && item.note == self.note).then_some(item)
    }
}
type Save = Box<dyn FnMut(usize, &Button) -> Result<()>>;
#[derive(Default)]
pub struct Catalog {
    current: Item,
    parents: Vec<(Item, ListWindow, usize)>,
    recent: Vec<Item>,
    window: ListWindow,
    revision: String,
    directory: PathBuf,
    learned: BTreeMap<String, Button>,
    save: Option<Save>,
    replacements: [String; 4],
    linking: Option<ListWindow>,
    error: bool,
}
impl Catalog {
    pub fn load(file: &Path) -> Result<Self> {
        let input = fs::read(file).map_err(|_| "Could not open the offline IR menu.")?;
        let value = Json::parse(input).ok_or("Invalid IR catalog")?;
        let mut catalog = Self::read(&value)?;
        catalog.directory = file.with_file_name("brands.jsonl");
        Ok(catalog)
    }
    pub fn read(menu: &Json) -> Result<Self> {
        if menu["version"] != 1 {
            return Err("Expected a version 1 IR menu or library.".into());
        }
        let mut catalog = Self::default();
        if menu["commands"].is_object() {
            catalog.current.title = "Learned buttons".into();
            for (name, entry) in menu["commands"].fields() {
                if entry.contains("origin") {
                    continue;
                }
                let label = name.split_once('.').map_or(name, |(_, key)| key);
                let button = Button::from_binding(
                    &json!({"label":label,"ir":entry}),
                    &[],
                    Binding::Ir,
                    "commands",
                )?;
                let Button::Ir {
                    source:
                        IrSource::Signal {
                            carrier_hz,
                            timings_us,
                        },
                    ..
                } = &button
                else {
                    return Err("Expected a learned button".into());
                };
                let summary = format!("{carrier_hz} Hz / {} timings", timings_us.len());
                let mut item = Item::new(name, &summary);
                item.button = name.into();
                item.items = vec![
                    Item::new(name, "Local recording"),
                    Item::new(summary, "Preview only"),
                ];
                catalog.current.items.push(item);
                catalog.learned.insert(name.into(), button);
            }
            if catalog.learned.is_empty() {
                catalog.current.items.push(Item::new(
                    "No learned buttons",
                    "Open imports in the catalog",
                ));
            }
        } else {
            if !matches!(menu["source"].text(), "OpenInfrared" | "IR trials")
                || menu["items"].entries().is_empty()
            {
                return Err("Expected an offline IR catalog, match or trial menu.".into());
            }
            if menu["source"] == "OpenInfrared" {
                catalog.revision = menu["revision"].string();
            }
            catalog.current =
                serde_json::from_value(menu.clone()).map_err(|_| "Invalid IR catalog")?;
        }
        catalog.reset_window();
        Ok(catalog)
    }
    pub fn save_to(&mut self, pages: &Pages, file: PathBuf) {
        self.enable(pages, move |slot, button| {
            settings::update(&file, |doc| {
                doc["pages"]["home"][HOME_SLOTS[slot]] = button.write()
            })
        });
    }
    pub fn enable(
        &mut self,
        pages: &Pages,
        save: impl FnMut(usize, &Button) -> Result<()> + 'static,
    ) {
        self.replacements = std::array::from_fn(|slot| match pages.bindings.home.ring[slot] {
            Key::Scenes => String::new(),
            Key::None => "Empty position".into(),
            _ => format!("Replace {}", pages.buttons[slot].describe()),
        });
        self.save = Some(Box::new(save));
        self.reset_window();
    }
    fn can_link(&self) -> bool {
        self.save.is_some()
            && !self.current.button.is_empty()
            && (!self.revision.is_empty() || self.learned.contains_key(&self.current.button))
    }
    fn reset_window(&mut self) {
        self.window = ListWindow::new(self.current.items.len() + usize::from(self.can_link()));
    }
    fn bind(&mut self, slot: usize) -> Option<(usize, Button)> {
        if self.replacements.get(slot)?.is_empty() {
            return None;
        }
        let item = &self.current;
        let button = if let Some(b) = self.learned.get(&item.button) {
            b.clone()
        } else {
            Button::Ir {
                label: item.title.clone(),
                source: IrSource::Catalog {
                    revision: self.revision.clone(),
                    profile: item.profile.clone(),
                    button: item.button.clone(),
                },
            }
        };
        if self.save.as_mut()?(slot, &button).is_err() {
            self.error = true;
            return None;
        }
        self.replacements[slot] = format!("Replace {}", button.describe());
        self.back();
        Some((slot, button))
    }
}
impl Browser for Catalog {
    fn scroll(&mut self, rows: i32) {
        self.window.scroll(rows);
    }
    fn open(&mut self, key: Key) -> Option<(usize, Button)> {
        let slot = self.window.first + key.row_slot()?;
        if self.linking.is_some() {
            return self.bind(slot);
        }
        if slot == self.current.items.len() && self.can_link() {
            self.linking = Some(self.window);
            self.window = ListWindow::new(4);
            self.error = false;
            return None;
        }
        let row = self.current.items.get_mut(slot)?;
        if !row.opens() {
            return None;
        }
        // Keep the outer directory entry when paging a brand into memory.
        let item = if row.offset.is_some() {
            row.load_brand(&self.directory).unwrap_or_else(|| Item {
                title: row.title.clone(),
                items: vec![Item::new("Index unavailable", "Rebuild the IR catalog")],
                ..Default::default()
            })
        } else {
            mem::take(row)
        };
        if !item.profile.is_empty() {
            self.recent
                .retain(|r| r.profile != item.profile || r.button != item.button);
            let mut copy = item.clone();
            copy.note = item
                .profile
                .split_once('/')
                .map_or(item.profile.as_str(), |(_, name)| name)
                .to_owned();
            self.recent.insert(0, copy);
            self.recent.truncate(ListWindow::VISIBLE);
        }
        self.parents
            .push((mem::replace(&mut self.current, item), self.window, slot));
        self.reset_window();
        None
    }
    fn back(&mut self) -> bool {
        if let Some(window) = self.linking.take() {
            self.window = window;
            return true;
        }
        let Some((mut parent, window, slot)) = self.parents.pop() else {
            return false;
        };
        if parent.items[slot].offset.is_none() {
            parent.items[slot] = mem::take(&mut self.current);
        }
        if self.parents.is_empty() && !self.recent.is_empty() {
            if !parent
                .items
                .last()
                .is_some_and(|i| i.title == "Recent buttons" && i.note == "This session")
            {
                parent
                    .items
                    .push(Item::new("Recent buttons", "This session"));
            }
            parent
                .items
                .last_mut()
                .unwrap()
                .items
                .clone_from(&self.recent);
        }
        self.current = parent;
        self.reset_window();
        self.window.set_first(window.first);
        true
    }
    fn show(&self, f: &mut Face) {
        f.list = self.window;
        if self.linking.is_some() {
            f.menu.title = if self.error {
                "Save failed"
            } else {
                "Save to Home"
            }
            .into();
            f.menu.rows = std::array::from_fn(|i| {
                let note = &self.replacements[i];
                Row::new(
                    format!("Save to {}", HOME_SLOTS[i]),
                    if note.is_empty() {
                        "Reserved for Scenes"
                    } else {
                        note
                    },
                    !note.is_empty(),
                )
            });
        } else {
            f.menu.title = if self.current.button.is_empty() {
                &self.current.title
            } else {
                "Key preview"
            }
            .into();
            f.menu.rows = std::array::from_fn(|i| {
                let index = self.window.first + i;
                match self.current.items.get(index) {
                    Some(item) => Row::new(&item.title, &item.note, item.opens()),
                    None if index == self.current.items.len() && self.can_link() => {
                        Row::new("Link to Home", "Choose a simulator button", true)
                    }
                    _ => Row::default(),
                }
            });
        }
    }
}

#[cfg(feature = "beamhound")]
mod guided;
#[cfg(feature = "beamhound")]
pub use guided::Guided;
