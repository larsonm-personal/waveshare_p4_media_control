//! One checked NVS write activates a wheel and its verified remote bank.
//! Keep the prior selector until a replacement has been read back. A
//! reviewed USB repair is distinct from either a local reset or a web edit.
use super::{
    handsets,
    records::{self, Bank, Flash, checksum},
};
use crate::prelude::*;
use puck_config::{
    self as config, Config, Edit, Installed, LocalEdit, Shortcut, editor, files, settings, setup,
    validation,
    wheel::{SwitchLink, merge, remove, scene_fields, select},
};
use puck_dial::model::Settings;
use puck_policy::documents::{MAX_RECORD, ROOM, Section};
use puck_profiles::{Kind, Record, Store, account::Account};
use std::sync::Arc;

const STORAGE: usize = MAX_RECORD + 128;
const CURRENT: Record = Record::blob("puck", "wheel_v2", STORAGE);
const PREVIOUS: Record = Record::blob("puck", "wheel_good", STORAGE);
const REQUEST: Record = Record::byte("puck", "restore_bank2");
const DISPLAY: Record = Record {
    namespace: "puck",
    name: "display_v1",
    kind: Kind::Number,
    limit: 8,
};
const SELECTOR: &str = "_remote_bank";
const STALE: &str = "The settings have changed.";

/// Observations only. Reporting an event cannot authorize a write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Invalid,
    Active(Bank),
    Restored,
    Recovered,
    ResetRequested,
    Cleared,
    ResetComplete,
    ResetFailed,
    Verified(Bank, usize),
    WifiReviewed { encrypted: bool },
    WifiSaved,
    HandsetsIncomplete,
    DriveReady,
}

pub trait Storage: Store {
    fn report(&self, _event: Event) {}

    /// Only a missing NVS index after confirmed CRC loss sets 'lost'.
    fn read_record(&self, key: Record, _lost: &mut bool) -> Result<Option<Vec<u8>>> {
        self.read(key)
    }
    fn update_record(&self, key: Record, value: Option<&[u8]>) -> Result<()> {
        self.replace(key, value)
    }
}
fn read(storage: &impl Storage, key: Record, lost: &mut bool) -> Result<Vec<u8>> {
    *lost = false;
    match storage.read_record(key, lost)? {
        None => Ok(Vec::new()),
        Some(data) if !data.is_empty() && data.len() <= STORAGE => Ok(data),
        _ => Err("Invalid wheel size".into()),
    }
}
fn write(storage: &impl Storage, key: Record, bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() || bytes.len() > STORAGE {
        return Err("Invalid wheel size".into());
    }
    storage.update_record(key, Some(bytes))?;
    if read(storage, key, &mut false)? != bytes {
        return Err("Wheel readback failed".into());
    }
    Ok(())
}

pub fn load_display(storage: &impl Store, s: &mut Settings) -> Result<bool> {
    let Some(data) = storage.read(DISPLAY)? else {
        return Ok(false);
    };
    let v = u64::from_le_bytes(data.try_into().map_err(|_| "Invalid preferences")?);
    let seconds = v & 65535;
    let minutes = (v >> 16) & 65535;
    let flags = v >> 32;
    if !(1..=3600).contains(&seconds)
        || !(1..=1440).contains(&minutes)
        || seconds > minutes * 60
        || flags > 15
    {
        return Err("Invalid preferences".into());
    }
    s.dark_after = seconds * 1000;
    s.sleep_after = minutes * 60000;
    s.elapsed = flags & 1 != 0;
    s.volume_ring = flags & 2 != 0;
    s.show_audio = flags & 4 != 0;
    s.show_video = flags & 8 != 0;
    Ok(true)
}
pub fn save_display(storage: &impl Store, s: &Settings) -> Result<()> {
    let flags = u64::from(s.elapsed)
        | (u64::from(s.volume_ring) << 1)
        | (u64::from(s.show_audio) << 2)
        | (u64::from(s.show_video) << 3);
    let value = (s.dark_after / 1000) | ((s.sleep_after / 60000) << 16) | (flags << 32);
    storage.replace(DISPLAY, Some(&value.to_le_bytes()))
}
#[derive(Clone, Eq, PartialEq)]
struct BankSelection {
    bank: Bank,
    digest: String,
}
impl BankSelection {
    fn matches(&self, flash: &dyn Flash) -> Result<bool> {
        Ok(checksum(records::installed(flash, self.bank)?)? == self.digest)
    }
}
fn selector(doc: &Json) -> Result<Option<BankSelection>> {
    let Some(v) = doc.get(SELECTOR) else {
        return Ok(None);
    };
    let Some(bank) = v[0].as_u64().and_then(Bank::from_number) else {
        return Err("Invalid remote bank".into());
    };
    if v.entries().len() != 2 || v[1].text().len() != 64 {
        return Err("Invalid remote bank".into());
    }
    Ok(Some(BankSelection {
        bank,
        digest: v[1].string(),
    }))
}
pub fn proposal(mut doc: Json, layout: &setup::Layout) -> Result<String> {
    layout.store(&mut doc)?;
    let raw = doc.to_string();
    if raw.len() > MAX_RECORD {
        return Err("Wheel too large".into());
    }
    Ok(raw)
}
fn decode(mut doc: Json) -> Result<(Json, setup::Layout)> {
    if doc.contains(SELECTOR) || doc.to_string().len() > MAX_RECORD {
        return Err("Invalid wheel".into());
    }
    let layout = setup::Layout::restore(&doc)?;
    remove(&mut doc, "setup");
    validation::check(Section::Wheel, &doc)?;
    if !doc["pages"].is_object() || !doc["scenes"].is_array() {
        return Err("Incomplete wheel".into());
    }
    Ok((doc, layout))
}

mod activation;
mod recovery;
pub use activation::{Approval, Review};

pub struct Wheel<S> {
    pub storage: S,
    pub flash: Arc<dyn Flash>,
    pub installed: Installed,
    pub setup: setup::Layout,
    selection: Option<BankSelection>,
    pub revision: u64,
    active: bool,
    baseline: String,
    displaced: Option<String>,
    healthy: bool,
    reset_failed: bool,
    repair: bool,
    pub lighting: BTreeSet<String>,
}
impl<S: Storage> Wheel<S> {
    pub fn new(storage: S, flash: Arc<dyn Flash>) -> Self {
        Self {
            storage,
            flash,
            installed: files::factory().clone(),
            setup: setup::factory().clone(),
            selection: None,
            revision: 0,
            active: false,
            baseline: String::new(),
            displaced: None,
            healthy: false,
            reset_failed: false,
            repair: false,
            lighting: BTreeSet::new(),
        }
    }
    pub fn valid(&self) -> bool {
        self.healthy && !self.reset_failed
    }
    pub fn recovered(&self) -> bool {
        self.displaced.is_some()
    }
    pub fn reset_failed(&self) -> bool {
        self.reset_failed
    }
    pub fn bank(&self) -> Option<Bank> {
        self.selection.as_ref().map(|s| s.bank)
    }
    fn next(&self) -> Bank {
        // The unbanked factory image starts at the beginning of the partition.
        match self.bank() {
            Some(Bank::Second) => Bank::First,
            Some(Bank::First) | None => Bank::Second,
        }
    }
    pub fn document(&self) -> &Json {
        &self.installed.wheel
    }
    pub fn choices(&self) -> Json {
        self.document()
            .get("remotes")
            .cloned()
            .unwrap_or_else(Json::object)
    }
    pub fn files(&self, templates: bool) -> Result<Vec<String>> {
        files::render(
            if templates {
                &files::factory().wheel
            } else {
                self.document()
            },
            templates,
        )
    }
    fn links(&mut self) {
        match Account::load(&self.storage, &self.installed.model.plan.roles) {
            Ok(Some(account)) => {
                Arc::make_mut(&mut self.installed.model).switch_links = account
                    .switches
                    .iter()
                    .map(|assignment| {
                        if assignment.is_none() {
                            SwitchLink::Unlinked
                        } else {
                            SwitchLink::Linked
                        }
                    })
                    .collect();
                self.lighting = account.lighting.into_keys().collect();
            }
            Err(_) => {
                let count = self.installed.model.switches().len();
                Arc::make_mut(&mut self.installed.model).switch_links =
                    vec![SwitchLink::Invalid; count];
            }
            _ => {}
        }
    }
    fn next_revision(&self) -> Result<u64> {
        self.revision
            .checked_add(1)
            .ok_or_else(|| "Settings generation exhausted".into())
    }
    pub fn save_edit(&mut self, edit: &Edit) -> Result<()> {
        if edit.reload
            || !self.valid()
            || self.recovered()
            || self.selection.is_none()
            || !edit.matches(self.document())
        {
            return Err(STALE.into());
        }
        self.save_installed(&edit.next)?;
        self.installed = edit.next.clone();
        self.active = true;
        Ok(())
    }
    pub fn save_local(&mut self, edits: &LocalEdit) -> Result<()> {
        if !self.valid() {
            return Err("Settings unavailable".into());
        }
        let edit = Edit::local(&self.installed, edits)?;
        if !self.active
            && !edits.pages()
            && let Some(s) = &edits.display
        {
            let revision = self.next_revision()?;
            save_display(&self.storage, s)?;
            self.revision = revision;
        } else {
            self.save_installed(&edit.next)?;
        }
        self.installed = edit.next;
        Ok(())
    }
    pub fn save_shortcuts(&mut self, list: &[Shortcut]) -> Result<()> {
        self.save_local(&LocalEdit {
            shortcuts: Some(list.into()),
            ..Default::default()
        })
    }
    pub fn section(&self, name: &str, devices: editor::Devices<'_>) -> Result<Json> {
        let wheel = self.document();
        Ok(match name {
            "display" => wheel["display"].clone(),
            "scenes" => {
                let mut view = Json::object();
                view["scenes"] = wheel["scenes"].clone();
                view["bindings"] = scene_fields(wheel)?;
                view["groups"] = Json::Array(
                    wheel["subscenes"]
                        .fields()
                        .map(|(id, g)| json!({"id":id,"label":g["label"]}))
                        .collect(),
                );
                view
            }
            "room" => {
                let mut view = Json::object();
                view["room"] = select(wheel, ROOM);
                view["scenes"] = Json::Array(
                    wheel["scenes"]
                        .entries()
                        .iter()
                        .map(|s| json!({"id":s["id"],"label":s["label"]}))
                        .collect(),
                );
                view
            }
            "pages" => editor::editor(
                wheel["pages"].clone(),
                &wheel["scenes"],
                &self.installed.model.plan.roles,
                editor::Devices {
                    lighting: Some(&self.lighting),
                    ..devices
                },
            ),
            _ => return Err("Unknown settings section".into()),
        })
    }
    pub fn review_section(&self, section: &str, input: &str) -> Result<Option<String>> {
        // A syntactically valid replacement can still bind a protected
        // outlet or make a scene invalid. Check the complete proposal
        // before consuming the one-use Webmin grant.
        let edit = self
            .installed
            .with_section(section, input, self.revision, self.revision)?;
        let next = Arc::unwrap_or_clone(edit.wheel);
        if files::changes(self.document(), &next, self.revision, self.revision)?.is_empty() {
            Ok(None)
        } else {
            proposal(next, &self.setup).map(Some)
        }
    }
    pub fn review(
        &self,
        input: &[String],
        layout: &setup::Layout,
        artwork: bool,
    ) -> Result<(String, Option<String>)> {
        let next = Arc::unwrap_or_clone(Installed::read(input)?.wheel);
        let mut changed = files::changes(self.document(), &next, self.revision, self.revision)?;
        for (yes, name) in [(artwork, "remotes"), (layout != &self.setup, "setup")] {
            if yes {
                if !changed.is_empty() {
                    changed.push_str(", ");
                }
                changed.push_str(name);
            }
        }
        let text = if changed.is_empty() {
            None
        } else {
            Some(proposal(next, layout)?)
        };
        Ok((changed, text))
    }
}
