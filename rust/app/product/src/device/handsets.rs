//! Handset installation and read leases. No SVG or compressed record
//! travels with an equipment command. One owner switches the active bank.
use super::records::*;
use crate::{
    config::{
        self, artwork,
        handsets::{self, Profile},
    },
    live::{Handset, Loader},
    prelude::*,
};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

pub struct Factory {
    pub id: &'static str,
    pub map: usize,
    pub svg: usize,
    compressed: &'static [u8],
}
pub static FACTORY: &[Factory] = include!(concat!(env!("OUT_DIR"), "/handsets.rs"));
impl Factory {
    pub fn unpack(&self) -> Result<(String, String)> {
        let mut bytes = inflate(self.compressed, self.map + self.svg)?;
        let svg = bytes.split_off(self.map);
        Ok((
            String::from_utf8(bytes).map_err(|_| "Invalid factory layout")?,
            String::from_utf8(svg).map_err(|_| "Invalid factory artwork")?,
        ))
    }
    pub fn get(id: &str) -> Result<&'static Self> {
        FACTORY
            .iter()
            .find(|p| p.id == id)
            .ok_or("Factory handset unavailable".into())
    }
}
pub fn check(profile: &str, svg: &str) -> Result<Json> {
    if profile.is_empty() || profile.len() > MAP || svg.is_empty() || svg.len() > DRAWING {
        return Err("Check handset size".into());
    }
    let doc = config::local(profile, true).map_err(|_| "Check remote layout")?;
    if doc["image"]["sha256"] != checksum(svg)? {
        return Err("Drawing mismatch".into());
    }
    Ok(doc)
}
pub fn prepare(doc: &mut Json, svg: &mut String, hide: &Json) -> Result<()> {
    if artwork::prepare(doc, svg, hide)? {
        doc["image"]["sha256"] = checksum(svg)?.into();
    }
    Ok(())
}
pub fn compile(role: &str, choice: &Json, profile: &str, mut svg: String) -> Result<Vec<u8>> {
    let mut doc = check(profile, &svg)?;
    let hidden =
        handsets::bind(&mut doc, role, choice, false).map_err(|_| "Check remote layout")?;
    if artwork::selected_art(&mut doc, &mut svg, &hidden).map_err(|_| "Check SVG artwork")? {
        doc["image"]["sha256"] = checksum(&svg)?.into();
    }
    handsets::strip_tags(&mut doc);
    compress(doc.to_string().as_bytes(), svg.as_bytes())
}
pub fn factory_pack(choices: &Json) -> Result<Vec<u8>> {
    let mut records = Records::default();
    for (i, role) in ROLES.into_iter().enumerate() {
        if let Some(choice) = choices.get(role) {
            let (profile, svg) = Factory::get(choice["profile"].text())?.unpack()?;
            records[i] = compile(role, choice, &profile, svg)?;
        }
    }
    pack(&records)
}
pub type Fingerprints = [String; 4];
pub fn fingerprints(
    choices: &Json,
    mut read: impl FnMut(&str, &str, usize) -> Option<Vec<u8>>,
) -> Result<Fingerprints> {
    let mut result = Fingerprints::default();
    for (i, role) in ROLES.into_iter().enumerate() {
        let Some(choice) = choices.get(role) else {
            continue;
        };
        let id = choice["profile"].text();
        let mut digest = |name, limit| {
            read(id, name, limit)
                .map(checksum)
                .transpose()
                .map(Option::unwrap_or_default)
        };
        result[i] = format!(
            "{}/{}",
            digest("profile.jsonc", MAP)?,
            digest("face.svg", DRAWING)?
        );
    }
    Ok(result)
}
pub fn proposal(
    flash: &dyn Flash,
    bank: i32,
    saved: &Json,
    selected: &Json,
    before: &Fingerprints,
    after: &Fingerprints,
    mut read: impl FnMut(&str) -> Result<(String, String)>,
) -> Result<Vec<u8>> {
    if saved == selected && before == after {
        return Ok(Vec::new());
    }
    let mut records = Records::default();
    for (i, role) in ROLES.into_iter().enumerate() {
        let Some(choice) = selected.get(role) else {
            continue;
        };
        records[i] = if bank >= 0 && before[i] == after[i] && saved.get(role) == Some(choice) {
            let bytes = record(flash, role, bank)?;
            Pair::decode(&bytes)?.read(role)?;
            bytes
        } else {
            let (map, svg) = read(choice["profile"].text())?;
            compile(role, choice, &map, svg)?
        };
    }
    pack(&records)
}

/// A single load observes the epoch and slot together. Re-selecting the
/// same bank invalidates every old handle, even after a round trip.
pub struct Library {
    flash: Arc<dyn Flash>,
    active: AtomicU32,
}
impl Library {
    pub fn new(flash: Arc<dyn Flash>) -> Arc<Self> {
        Arc::new(Self {
            flash,
            active: AtomicU32::new(0),
        })
    }
    pub fn select(&self, bank: i32) -> Result<()> {
        if !(-1..=1).contains(&bank) {
            return Err("Invalid handset selection".into());
        }
        let next = (self.active.load(Ordering::Acquire) & !3)
            .checked_add(4)
            .ok_or("Handset generation exhausted")?;
        self.active
            .store(next + (bank + 1) as u32, Ordering::Release);
        Ok(())
    }
    pub fn load(self: &Arc<Self>, role: &str) -> Result<Selection> {
        let epoch = self.active.load(Ordering::Acquire);
        let bytes = record(self.flash.as_ref(), role, (epoch & 3) as i32 - 1)?;
        let profile = Pair::decode(&bytes)?.read(role)?;
        let source = Source {
            library: self.clone(),
            role: role.into(),
            epoch,
            digest: checksum(bytes)?,
        };
        if !source.valid() {
            return Err("Handset selection changed".into());
        }
        Ok(Selection {
            profile,
            source: Arc::new(source),
        })
    }
    pub fn loader(self: &Arc<Self>) -> Loader {
        let library = self.clone();
        Box::new(move |role| {
            let _read = super::timing::Span::new("readmap");
            let Selection { profile, source } = library.load(role).ok()?;
            let identity = source.clone();
            Some(Handset {
                profile,
                current: Some(Arc::new(move || identity.valid())),
                svg: Arc::new(move || source.svg().ok()),
            })
        })
    }
    pub fn bytes(&self, role: &str) -> Result<Vec<u8>> {
        record(
            self.flash.as_ref(),
            role,
            (self.active.load(Ordering::Acquire) & 3) as i32 - 1,
        )
    }
}
pub struct Selection {
    pub profile: Profile,
    pub source: Arc<Source>,
}
pub struct Source {
    library: Arc<Library>,
    role: String,
    epoch: u32,
    digest: String,
}
impl Source {
    pub fn valid(&self) -> bool {
        self.library.active.load(Ordering::Acquire) == self.epoch
    }
    pub fn svg(&self) -> Result<Arc<str>> {
        if !self.valid() {
            return Err("Handset selection changed".into());
        }
        let packed = record(
            self.library.flash.as_ref(),
            &self.role,
            (self.epoch & 3) as i32 - 1,
        )?;
        if checksum(&packed)? != self.digest {
            return Err("Handset art changed".into());
        }
        let pair = Pair::decode(&packed)?;
        let art = std::str::from_utf8(pair.svg()).map_err(|_| "Invalid handset drawing")?;
        if !self.valid() {
            return Err("Handset selection changed".into());
        }
        Ok(Arc::from(art))
    }
}
