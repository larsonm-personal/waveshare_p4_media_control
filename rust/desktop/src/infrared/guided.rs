use super::*;
use ir_picker::{Action, Capture, Database, Picker};
use serde::de::{self, MapAccess, Visitor};
use std::fmt;

// A recording's insertion order is its position in the capture list.
// Read the object directly instead of sorting it into a JSON map.
#[derive(Deserialize)]
struct Library {
    version: u32,
    #[serde(deserialize_with = "presses")]
    commands: Vec<Capture>,
}
fn presses<'de, D: serde::Deserializer<'de>>(
    reader: D,
) -> std::result::Result<Vec<Capture>, D::Error> {
    struct Commands;
    impl<'de> Visitor<'de> for Commands {
        type Value = Vec<Capture>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a map of IR commands")
        }
        fn visit_map<M: MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Vec<Capture>, M::Error> {
            let mut captures = Vec::new();
            while let Some((name, entry)) = map.next_entry::<String, Json>()? {
                if entry.contains("origin") {
                    continue;
                }
                let mut timings = Vec::new();
                for (i, value) in entry["timings_us"].entries().iter().enumerate() {
                    let t = value.as_i64().unwrap_or_default();
                    if t == 0 || t.unsigned_abs() > 100000 || (i % 2 == 0) != (t > 0) {
                        return Err(de::Error::custom(
                            "Expected alternating IR marks and spaces.",
                        ));
                    }
                    timings.push(t.unsigned_abs() as u32);
                }
                if timings.len() % 2 == 0 {
                    timings.pop();
                }
                if timings.len() >= 3 {
                    captures.push(Capture::recorded(name, timings));
                }
            }
            Ok(captures)
        }
    }
    reader.deserialize_map(Commands)
}
fn saved(file: &Path) -> Result<Vec<Capture>> {
    let data = fs::read(file).map_err(|_| "Cannot open the saved IR library.")?;
    let input: Library =
        serde_json::from_slice(&data).map_err(|_| "Invalid IR command library.")?;
    if input.version != 1 {
        return Err("Expected a version 1 IR command library.".into());
    }
    Ok(input.commands)
}
pub struct Guided {
    picker: Picker,
    window: ListWindow,
    offsets: Vec<i32>,
}
impl Guided {
    pub fn load(source: Option<&Path>, library: Option<PathBuf>) -> Result<Self> {
        let mut db = match source {
            Some(path) => Database::open(path)?,
            None => ir_picker::example(),
        };
        if let Some(file) = library {
            db.recordings(move || saved(&file))?;
        }
        let picker = Picker::new(db);
        let window = ListWindow::new(picker.rows().len());
        Ok(Self {
            picker,
            window,
            offsets: Vec::new(),
        })
    }
    fn refresh(&mut self, first: i32) {
        self.window = ListWindow::new(self.picker.rows().len());
        self.window.scroll(first);
    }
}
impl Browser for Guided {
    fn scroll(&mut self, rows: i32) {
        self.window.scroll(rows);
    }
    fn open(&mut self, key: Key) -> Option<(usize, Button)> {
        let index = self.window.first as usize + key.row_slot()?;
        let action = self.picker.rows().get(index)?.action;
        if self.picker.choose(index) {
            if action == Action::Restart {
                self.offsets.clear();
            } else {
                self.offsets.push(self.window.first);
            }
            self.refresh(0);
        } else if action == Action::Refresh {
            self.refresh(self.window.first);
        }
        None
    }
    fn back(&mut self) -> bool {
        if !self.picker.back() {
            return false;
        }
        let first = self.offsets.pop().unwrap_or_default();
        self.refresh(first);
        true
    }
    fn show(&self, f: &mut Face) {
        f.menu.title = self.picker.title().into();
        f.list = self.window;
        f.menu.rows =
            std::array::from_fn(
                |i| match self.picker.rows().get(self.window.first as usize + i) {
                    Some(r) => Row::new(&r.title, &r.note, r.enabled()),
                    None => Row::default(),
                },
            );
    }
}
