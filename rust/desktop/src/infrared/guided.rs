use super::*;
use ir_picker::{Action, Capture, Database, Picker};
use ir_records::CaptureId;
use serde::Deserialize;
use serde::de::{self, MapAccess, Visitor};
use std::collections::BTreeSet;
use std::fmt;

// A recording's insertion order is its position in the capture list.
// Read the object directly instead of sorting it into a JSON map.
#[derive(serde::Deserialize)]
struct Library {
    version: u32,
    #[serde(deserialize_with = "presses")]
    commands: Vec<Capture>,
}

#[derive(Deserialize)]
struct CaptureInfo {
    boot: u32,
    id: u32,
    #[serde(default)]
    similar: bool,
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
            let mut seen = BTreeSet::new();
            while let Some((name, entry)) = map.next_entry::<String, Json>()? {
                if entry.contains("origin") {
                    continue;
                }
                let identity = if let Some(metadata) = entry.get("capture") {
                    if !metadata.is_object() {
                        return Err(de::Error::custom("Expected an IR capture object."));
                    }
                    let info = CaptureInfo::deserialize(metadata).map_err(de::Error::custom)?;
                    let key = CaptureId::new(info.boot, info.id)
                        .map_err(|_| de::Error::custom("Invalid IR capture identity."))?;
                    if info.similar || seen.contains(&key) {
                        continue;
                    }
                    Some(key)
                } else {
                    None
                };
                let raw = puck_config::ir_timings(&entry["timings_us"])
                    .map_err(|_| de::Error::custom("Invalid IR waveform."))?;
                let timings = raw.into_iter().map(i32::unsigned_abs).collect();
                let mut capture = Capture::recorded(name, timings);
                if let Some(key) = identity {
                    seen.insert(key);
                    capture.identity = Some(key.parts());
                }
                captures.push(capture);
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
    offsets: Vec<usize>,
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
    fn refresh(&mut self, first: usize) {
        self.window = ListWindow::new(self.picker.rows().len());
        self.window.set_first(first);
    }
}
impl Browser for Guided {
    fn scroll(&mut self, rows: i32) {
        self.window.scroll(rows);
    }
    fn open(&mut self, key: Key) -> Option<(usize, Button)> {
        let index = self.window.first + key.row_slot()?;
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
            std::array::from_fn(|i| match self.picker.rows().get(self.window.first + i) {
                Some(r) => Row::new(&r.title, &r.note, r.enabled()),
                None => Row::default(),
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_one_answer_per_capture_without_merging_similar_buttons_after_reboot() {
        let library: Library = serde_json::from_str(
            r#"{"version":1,"commands":{
            "first":{"timings_us":[500,-600,500],"capture":{"boot":20,"id":5,"similar":false}},
            "alias":{"timings_us":[500,-600,500],"capture":{"boot":20,"id":5}},
            "held":{"timings_us":[502,-605,499],"capture":{"boot":20,"id":6,"similar":true}},
            "second":{"timings_us":[500,-600,500],"capture":{"boot":21,"id":5}},
            "import":{"timings_us":[500,-600,500],"origin":{"database":"catalog"}},
            "Press 8":{"timings_us":[600,-400,600,-50000]}
        }}"#,
        )
        .unwrap();
        let names: Vec<_> = library
            .commands
            .iter()
            .map(|item| item.name.as_str())
            .collect();
        assert_eq!(names, ["first", "second", "Press 8"]);
        let first = &library.commands[0];
        let mut renamed = first.clone();
        renamed.name = "new label".into();
        assert!(first.same_press(&renamed));
        let mut after_reboot = library.commands[1].clone();
        after_reboot.name.clone_from(&first.name);
        assert!(!first.same_press(&after_reboot));
        assert_ne!(first, &after_reboot);
        assert_eq!(library.commands.last().unwrap().timings, [600, 400, 600]);
    }

    #[test]
    fn malformed_or_oversize_recordings_never_reach_the_picker() {
        for times in [
            json!([1, -1]),
            json!([500, -600, 500, -100001]),
            json!([500, -600, 4294967796u64]),
            json!([500, 600, 500]),
            json!([500, -600, 1.5]),
            json!(vec![1; 7169]),
        ] {
            let doc = json!({"version":1,"commands":{"sample":{"timings_us": times}}});
            assert!(serde_json::from_value::<Library>(doc).is_err());
        }
    }

    #[test]
    fn invalid_capture_identity_is_never_read_as_an_ordinary_recording() {
        for capture in [
            json!({"boot":1,"id":0}),
            json!({"boot":-1,"id":1}),
            json!({"boot":1,"id":2147483648u64}),
            json!({"boot":2,"id":1,"similar":1}),
            json!([1, 2, false]),
            Json::Null,
        ] {
            let doc = json!({"version":1,"commands":{"sample":{"timings_us":[500,-600,500],"capture":capture}}});
            assert!(serde_json::from_value::<Library>(doc).is_err());
        }
    }
}
