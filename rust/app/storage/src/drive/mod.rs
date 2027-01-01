//! Only a clean mass-storage handoff may stage an edit. Independent
//! credential forms are always scrubbed, even if one edit is malformed.
mod files;
use super::{
    handsets::{self, FACTORY, Fingerprints},
    records::{DRAWING, MAP},
    wheel::{Approval, Event, Review, Storage, Wheel},
};
use crate::prelude::*;
pub use files::{Drive, Filesystem, Info};
use puck_config::{files as documents, setup};
use puck_policy::documents::{FILES, MAX_FILE};
use puck_profiles::{
    self, Secret,
    account::{self, Access, Enrollment},
    wifi,
};

pub const WIFI_FILE: &str = "wifi_password_entry.json";
pub enum Change {
    Wifi(wifi::Settings),
    Account(account::Proposal),
    Wheel {
        summary: String,
        record: String,
        pack: Vec<u8>,
        ticket: Approval,
    },
    Unchanged,
}
impl Change {
    pub fn apply(
        self,
        wheel: &mut Wheel<impl Storage + Access>,
        account: &mut Enrollment,
    ) -> Result<()> {
        match self {
            Self::Wifi(next) => {
                next.save(&wheel.storage).map_err(|_| "Cannot save Wi-Fi")?;
                wheel.storage.report(Event::WifiSaved);
                Ok(())
            }
            Self::Account(proposal) => account.apply(&wheel.storage, proposal),
            Self::Wheel {
                record,
                pack,
                ticket,
                ..
            } => wheel.commit(&record, &pack, &ticket),
            Self::Unchanged => Ok(()),
        }
    }
}
impl<F: Filesystem> Drive<F> {
    fn entries(
        &self,
        wheel: &Wheel<impl Storage>,
        inspect: bool,
    ) -> Result<(Option<wifi::Settings>, Secret<Vec<u8>>)> {
        let ha = self.writable(account::TOKEN_FILE).and_then(|()| {
            puck_profiles::reset_entry(
                &self.path(account::TOKEN_FILE),
                account::TOKEN_TEMPLATE,
                account::ENTRY_LIMIT,
                inspect,
            )
        });
        self.writable(WIFI_FILE)
            .map_err(|_| "Cannot restore Wi-Fi entry")?;
        let wifi = wifi::Settings::inspect_file(&wheel.storage, &self.path(WIFI_FILE), inspect)?;
        if let Some(s) = &wifi {
            wheel.storage.report(Event::WifiReviewed {
                encrypted: s.encrypted,
            });
        }
        Ok((wifi, ha?))
    }
    fn fingerprint(&self, choices: &Json) -> Result<Fingerprints> {
        handsets::fingerprints(choices, |id, name, max| {
            self.read(&format!("remotes/{id}/{name}"), max)
                .ok()
                .map(String::into_bytes)
        })
    }
    fn publish(&self, name: &str, body: &str, locked: bool) -> Result<()> {
        if body.len() > MAX_FILE {
            return Err("Document too large".into());
        }
        self.refresh(name, body, locked)?;
        self.filesystem.published(name, body, locked);
        Ok(())
    }
    fn export_settings(&self, wheel: &Wheel<impl Storage>) -> Result<()> {
        self.entries(wheel, false)?;
        for name in ["pages", "pages/setup"] {
            self.directory(name).map_err(|_| "Cannot prepare pages")?;
        }
        for locked in [false, true] {
            let bodies = wheel.files(locked)?;
            for (file, body) in FILES.iter().zip(bodies) {
                let name = if locked {
                    documents::example(file)
                } else {
                    file.name.into()
                };
                self.publish(&name, &body, locked)
                    .map_err(|_| "Cannot prepare settings")?;
            }
            let pages = if locked {
                setup::factory()
            } else {
                &wheel.setup
            };
            for page in &pages.0 {
                self.publish(
                    if locked { page.example } else { page.live },
                    &page.render(locked),
                    locked,
                )
                .map_err(|_| "Cannot prepare setup")?;
            }
            let text = account::render(&wheel.storage, &wheel.installed.model.plan.roles, locked)?;
            self.publish(
                if locked {
                    account::EXAMPLE
                } else {
                    account::LIVE
                },
                &text,
                locked,
            )
            .map_err(|_| "Cannot prepare HA file")?;
        }
        Ok(())
    }

    /// Rebuild the editable copies after the active wheel and credentials
    /// have been reset. Scrub private entries before optional artwork. A
    /// damaged disk can require separate repair and must not block boot.
    pub fn restore_files(&self, wheel: &Wheel<impl Storage>) -> Result<()> {
        self.export_settings(wheel)?;
        self.publish_handsets(true, None)
    }

    pub fn prepare(&self, wheel: &Wheel<impl Storage>) -> Result<Fingerprints> {
        // Repeat the credential scrub at every handoff, including after
        // a reset interrupted by a full or unavailable volume.
        self.export_settings(wheel)?;
        // Running out of space for optional examples must not hide the
        // drive or prevent repairing a conflicting user directory.
        if self.publish_handsets(false, None).is_err() {
            wheel.storage.report(Event::HandsetsIncomplete);
        }
        wheel.storage.report(Event::DriveReady);
        self.fingerprint(&wheel.choices())
    }
    pub fn publish_handsets(&self, restore: bool, only: Option<&str>) -> Result<()> {
        self.directory("remotes")?;
        let mut found = false;
        let mut complete = true;
        for stock in FACTORY {
            if only.is_some_and(|id| id != stock.id) {
                continue;
            }
            found = true;
            if self.publish_pair(stock, restore).is_err() {
                complete = false;
            }
        }
        if found && complete {
            Ok(())
        } else {
            Err("Cannot publish handsets".into())
        }
    }
    fn publish_pair(&self, stock: &handsets::Factory, restore: bool) -> Result<()> {
        let target = format!("remotes/{}", stock.id);
        let seed = match self.filesystem.info(&target)? {
            None => true,
            Some(v) if v.dir => false,
            _ => return Err("Conflicting handset folder".into()),
        };
        if !seed && !restore {
            for name in ["profile.jsonc", "face.svg"] {
                self.writable(&format!("{target}/{name}"))?;
            }
            return Ok(());
        }
        // Reserve one entire app slot while provisioning stock artwork.
        let (free, cluster) = self.filesystem.space()?;
        if cluster == 0 {
            return Err("No drive capacity".into());
        }
        let mut growth = usize::from(seed);
        for (name, size) in [("profile.jsonc", stock.map), ("face.svg", stock.svg)] {
            let have = if seed {
                0
            } else {
                match self.filesystem.info(&format!("{target}/{name}"))? {
                    None => 0,
                    Some(v) if !v.dir => v.size,
                    _ => return Err("Conflicting handset file".into()),
                }
            };
            growth += size
                .div_ceil(cluster)
                .saturating_sub(have.div_ceil(cluster));
        }
        if growth > 0 && free < growth + (6usize * 1024 * 1024).div_ceil(cluster) {
            return Err("Drive full".into());
        }
        let folder = if seed { "remotes/.factory" } else { &target };
        if seed {
            self.directory(folder)?;
        }
        let (map, svg) = stock.unpack()?;
        self.refresh(&format!("{folder}/profile.jsonc"), &map, false)?;
        self.refresh(&format!("{folder}/face.svg"), &svg, false)?;
        if seed {
            std::fs::rename(self.path(folder), self.path(&target))
                .map_err(|_| "Cannot complete handset folder")?;
        }
        Ok(())
    }
    /// A comment-only edit takes precedence over a leftover .bin. A new
    /// setup layout can only be approved using the still-installed layout.
    pub fn review(
        &self,
        wheel: &Wheel<impl Storage + Access>,
        account: &mut Enrollment,
        before: &Fingerprints,
    ) -> Result<Option<Change>> {
        let (wifi, token) = self.entries(wheel, true)?;
        let roles = &wheel.installed.model.plan.roles;
        let current = account::render(&wheel.storage, roles, false)?;
        let read = self.read(account::LIVE, MAX_FILE).map(Secret::new);
        if !read.as_ref().is_ok_and(|text| **text == current) {
            self.refresh(account::LIVE, &current, false)
                .map_err(|_| "Cannot restore HA file")?;
        }
        let text = read.map_err(|_| "Check home_assistant.jsonc")?;
        let account_edit = *text != current || !token.is_empty();
        let files = FILES
            .iter()
            .map(|file| self.read(file.name, MAX_FILE))
            .collect::<Result<Vec<_>>>()
            .map_err(|_| "Check live files")?;
        let mut layout = wheel.setup.clone();
        let saved = wheel.choices();
        let after = self.fingerprint(&saved)?;
        let artwork = &after != before;
        let mut edited = artwork || files != wheel.files(false)?;
        for page in &mut layout.0 {
            let data = self.read(page.live, MAX_FILE).map_err(|_| page.live)?;
            if data != page.render(false) {
                page.read(&data).map_err(|_| page.live)?;
                edited = true;
            }
        }
        layout.validate()?;
        if account_edit && edited || wifi.is_some() && (account_edit || edited) {
            return Err("Save settings separately".into());
        }
        if let Some(wifi) = wifi {
            return Ok(Some(Change::Wifi(wifi)));
        }
        if account_edit {
            let update = account.stage_files(&wheel.storage, roles, &text, &token)?;
            return Ok(Some(update.map_or(Change::Unchanged, Change::Account)));
        }
        if !edited {
            return Ok(None);
        }
        let (summary, record) = wheel.review(&files, &layout, artwork).map_err(|s| {
            s.strip_prefix("Invalid JSON in ")
                .unwrap_or("Invalid wheel settings")
                .to_string()
        })?;
        let Some(record) = record else {
            return Ok(Some(Change::Unchanged));
        };
        let mut proposed = puck_config::local(&record, false)?;
        let selected =
            puck_config::wheel::remove(&mut proposed, "remotes").unwrap_or_else(Json::object);
        let pack = handsets::proposal(
            wheel.flash.as_ref(),
            wheel.bank(),
            &saved,
            &selected,
            before,
            &after,
            |id| {
                let base = format!("remotes/{id}");
                Ok((
                    self.read(&format!("{base}/profile.jsonc"), MAP)
                        .map_err(|_| "Check profile.jsonc")?,
                    self.read(&format!("{base}/face.svg"), DRAWING)
                        .map_err(|_| "Check face.svg")?,
                ))
            },
        )?;
        let ticket = wheel
            .review_key(&record, &pack, Review::Usb)
            .map_err(|_| "Settings changed")?;
        Ok(Some(Change::Wheel {
            summary,
            record,
            pack,
            ticket,
        }))
    }
}
