use super::{ButtonList, Capture, bridge::ffi, filter_buttons};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};

pub(crate) type Result<T> = std::result::Result<T, String>;
pub(crate) type Loader = Box<dyn FnMut() -> Result<Vec<Capture>>>;
#[derive(Default)]
pub struct Report {
    pub files: usize,
    pub decoded: usize,
    pub raw: usize,
    pub missing: usize,
    pub universal: usize,
}
pub struct Database {
    pub(crate) engine: cxx::UniquePtr<ffi::Engine>,
    pub captures: Vec<Capture>,
    pub demo: bool,
    pub(crate) reload: Option<Loader>,
}
fn path(p: &Path) -> Result<&str> {
    p.to_str().ok_or_else(|| "Expected a UTF-8 path".into())
}
impl Database {
    fn empty() -> Self {
        Self {
            engine: ffi::create(),
            captures: Vec::new(),
            demo: false,
            reload: None,
        }
    }
    pub fn load(file: &Path) -> Result<Self> {
        let mut db = Self::empty();
        let current = db
            .engine
            .pin_mut()
            .load(path(file)?)
            .map_err(|e| e.to_string())?;
        if !current {
            return Err("Rebuild this index with puck_ir_index.".into());
        }
        Ok(db)
    }
    pub fn build(folder: &Path) -> Result<Self> {
        let mut db = Self::empty();
        db.engine
            .pin_mut()
            .build(path(folder)?)
            .map_err(|e| e.to_string())?;
        Ok(db)
    }
    pub fn open(source: &Path) -> Result<Self> {
        if source.extension().is_some_and(|ext| ext == "bin") {
            Self::load(source)
        } else {
            Self::build(source)
        }
    }
    pub fn report(&self) -> Report {
        let e = &self.engine;
        Report {
            files: e.files(),
            decoded: e.decoded(),
            raw: e.raw(),
            missing: e.missing(),
            universal: e.universal(),
        }
    }
    pub fn save(&self, file: &Path) -> Result<()> {
        if self.engine.save(path(file)?).map_err(|e| e.to_string())? {
            Ok(())
        } else {
            Err("Could not write the Beamhound index.".into())
        }
    }
    pub(crate) fn brands(&self) -> BTreeMap<String, u32> {
        let mut seen = HashSet::new();
        let mut brands = BTreeMap::new();
        for id in 0..self.profiles() {
            let brand = self.engine.brand(id);
            if seen.insert(brand) {
                brands
                    .entry(self.engine.label(id).to_string())
                    .or_insert(brand);
            }
        }
        brands
    }

    pub fn profiles(&self) -> u32 {
        self.engine.size()
    }
    pub fn recordings(
        &mut self,
        mut load: impl FnMut() -> Result<Vec<Capture>> + 'static,
    ) -> Result<()> {
        let mut checked = move || {
            let batch = load()?;
            let mut names = HashSet::new();
            if batch
                .iter()
                .any(|press| press.name.trim().is_empty() || !names.insert(&press.name))
            {
                return Err("Each recording needs a distinct name.".into());
            }
            Ok(batch)
        };
        self.captures = checked()?;
        self.reload = Some(Box::new(checked));
        Ok(())
    }
    pub fn profile(&self, id: u32) -> Option<Profile> {
        if id >= self.profiles() {
            return None;
        }
        let e = &self.engine;
        Some(Profile {
            model: e.model(id),
            path: e.path(id),
            brand: e.label(id).to_string(),
            category: e.category(id),
            brand_id: e.brand(id),
            group: e.group(id).repr,
            set: e.set(id),
            raw: e.raw_only(id),
        })
    }
    pub fn signals(file: &Path) -> Result<Vec<Capture>> {
        let data = ffi::load_recording(path(file)?).map_err(|e| e.to_string())?;
        let mut signals = Vec::with_capacity(data.size());
        for i in 0..data.size() {
            let name = data.name(i);
            let button = power_alias(&name);
            signals.push(Capture {
                name,
                button: Some(button),
                identity: None,
                timings: data.timings(i),
            });
        }
        Ok(signals)
    }
    pub fn filter(&self, wanted: &[u8]) -> ButtonList {
        let engine = &self.engine;
        filter_buttons(
            engine.ranked().into_iter().map(|id| (id, engine.keys(id))),
            wanted,
        )
    }
    pub fn candidates(&self) -> &[u32] {
        self.engine.candidates().as_slice()
    }
    pub fn recover(&mut self, timings: &[u32]) -> &[u32] {
        self.engine.pin_mut().start(timings);
        self.candidates()
    }
    pub fn match_group(&mut self, profile: u32) -> bool {
        if profile >= self.profiles() {
            return false;
        }
        let brand = self.engine.brand(profile);
        let group = self.engine.group(profile);
        self.engine.pin_mut().start_brand(brand);
        self.engine.pin_mut().choose_group(group);
        true
    }
}
pub struct Profile {
    pub model: String,
    pub path: String,
    pub brand: String,
    pub category: String,
    pub brand_id: u32,
    pub group: u8,
    pub set: u32,
    pub raw: bool,
}
// The picker accepts discrete "on" and "off" presses for its first
// power question. All other questions need the actual button identity.
fn power_alias(name: &str) -> u8 {
    match ffi::classify(name) {
        ffi::Button::PowerOn | ffi::Button::PowerOff => ffi::Button::Power.repr,
        key => key.repr,
    }
}

impl Capture {
    pub fn power(&self) -> bool {
        self.button == Some(ffi::Button::Power.repr)
    }
    pub fn nec(name: &str, address: u32, command: u32) -> Self {
        Self::recorded(name, ffi::nec(address, command))
    }
}
/// Fictional handsets sharing Power. Volume, device and brand distinguish
/// three families. Only one Aster TV lists both Play and Menu.
pub fn example() -> Database {
    samples(false, false)
}
pub(crate) fn samples(raw: bool, mixed: bool) -> Database {
    let mut db = Database::empty();
    db.demo = true;
    let mut e = db.engine.pin_mut();
    for name in ["", "Aster", "Birch"] {
        e.as_mut().add_string(name);
    }
    for id in 0..=12 {
        let set = id % 12;
        let tv = set % 2 == 0;
        let name = if id == 12 {
            "Panel 100S".into()
        } else {
            format!("{} {}", if tv { "Panel" } else { "Amp" }, 100 + set)
        };
        let model = e.as_mut().add_string(&name);
        let group = if tv {
            ffi::Group::TV
        } else {
            ffi::Group::Receiver
        };
        e.as_mut()
            .add_remote(group, 1 + set / 2 % 2, model, if raw { 0 } else { set });
        if raw || mixed && id == 8 {
            continue;
        }
        let mut key = |name: &str, cmd| e.as_mut().add_key(id, ffi::classify(name).repr, 0x53, cmd);
        key("Power", 1);
        key("Vol_up", 10 + set / 4);
        key("Right", 30 + set);
        if set == 0 || set == 4 {
            key("Play", 50);
        }
        if set == 0 || set == 8 {
            key("Menu", 51);
        }
        if mixed && set == 4 {
            key("Play", 52);
        }
    }
    e.finish();
    for (name, cmd, button) in [("Sample Power", 1, "Power"), ("Sample Vol +", 10, "Vol_up")] {
        let mut capture = Capture::nec(name, 0x53, cmd);
        capture.button = Some(ffi::classify(button).repr);
        db.captures.push(capture);
    }
    db
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discrete_power_names_are_accepted_only_as_power() {
        for name in ["Power", "PWR_ON", "Power_Off"] {
            assert_eq!(power_alias(name), ffi::Button::Power.repr);
        }
        let menu = power_alias("Menu");
        assert_eq!(menu, ffi::classify("Menu").repr);
        assert_ne!(menu, ffi::Button::Power.repr);
        assert_ne!(power_alias("Unknown"), ffi::Button::Power.repr);
    }

    #[test]
    fn unclassified_power_frames_keep_separate_candidates() {
        let mut p = crate::Picker::new(samples(true, false));
        for name in ["Choose by brand", "Aster"] {
            let i = p.rows().iter().position(|r| r.title == name).unwrap();
            assert!(p.choose(i));
        }
        assert_eq!(p.title(), "Candidates");
        assert_eq!(p.rows().len(), 9);
    }
    #[test]
    fn filtering_does_not_change_matcher_evidence() {
        let mut db = samples(false, true);
        assert!(db.match_group(0));
        let list = db.filter(&[]);
        assert_eq!(list.total, 2);
        let menu = ffi::classify("Menu").repr;
        assert_eq!(list.choices, [(menu, 1)].into());
        assert_eq!(db.filter(&[menu]).sets.len(), 1);
        assert_eq!(db.candidates().len(), 4);
    }
}
