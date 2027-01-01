//! A commit selects one exact wheel and bank. Updating public copies
//! comes last so a full drive cannot repeat a successful activation.
use super::{
    Nvs,
    media::{Files, Media},
};
use crate::device::timing::Span;
use crate::platform::flash::REMOTES;
use crate::prelude::*;
use puck_config::files::{self, Edit, Installed};
use puck_policy::documents::FILES;
use puck_profiles::{account, devices::Devices, reset};
use puck_storage::handsets::{FACTORY, Library};
use puck_storage::records::{self, ROLES};
use puck_storage::wheel::{self, Review, Wheel};
use std::sync::{Arc, Mutex};

pub struct Settings {
    pub media: Media,
    pub saved: Devices,
    pub storage: Arc<Mutex<Wheel<Nvs>>>,
    pub library: Arc<Library>,
    pub installed: Installed,
    pub positions: puck_controller::live::Positions,
    pub generation: u64,
    pub warning: String,
    pub fingerprint: String,
}

fn public(wheel: &Json, template: bool) -> Result<Files> {
    let values = files::render(wheel, template)?;
    Ok(FILES
        .iter()
        .zip(values)
        .map(|(file, value)| {
            let path = if template {
                files::example(file)
            } else {
                file.name.into()
            };
            (path, value.into_bytes())
        })
        .collect())
}
fn boot(storage: &mut Wheel<Nvs>) {
    storage.boot(|| {
        #[cfg(feature = "board")]
        crate::device::usb::Volume::mount(true)?.publish_handsets(true, None)?;
        Ok(())
    });
}
impl Settings {
    pub fn pending_reset() -> Result<Option<reset::Pending>> {
        reset::resume(&Nvs, |key| Nvs.write(key, None, true), Nvs::forget_key)
    }

    pub fn open() -> Result<Self> {
        // Resume before loading network credentials or exposing the drive.
        let reset = Self::pending_reset()?;
        let media = Media::mount()?;
        let saved = Devices::open(&Nvs)?;
        let mut wheel = Wheel::new(Nvs, Arc::new(REMOTES));
        boot(&mut wheel);
        let library = Library::new(wheel.flash.clone());
        let installed = wheel.installed.clone();
        let mut settings = Self {
            media,
            saved,
            storage: Arc::new(Mutex::new(wheel)),
            library,
            installed,
            positions: Default::default(),
            generation: 1,
            warning: String::new(),
            fingerprint: String::new(),
        };
        if let Some(request) = reset {
            settings.complete_reset(request)?;
        } else if let Err(e) = settings.import() {
            settings.warning = "Check the edited files. Using saved settings.".into();
            println!("OUTPUT USB settings rejected. Keeping the saved wheel.");
            let _ = e;
            settings.recollect()?;
        }
        Ok(settings)
    }
    pub fn wheel(&self) -> &Json {
        &self.installed.wheel
    }
    fn import(&mut self) -> Result<()> {
        self.stock(false)?;
        let (recovered, valid, bank) = {
            let w = self.storage.lock().unwrap();
            (w.recovered(), w.valid(), w.bank())
        };
        if !valid || recovered {
            self.warning = if recovered {
                "Handset storage damaged. Using the previous approved settings."
            } else {
                "Check handset storage. Confirm a stock restore on the puck."
            }
            .into();
            self.recollect()?;
        } else if cfg!(feature = "board") && bank.is_some() {
            self.recollect()?;
        } else {
            let mut sources = files::render(self.wheel(), false)?;
            for (file, s) in FILES.iter().zip(&mut sources) {
                if let Some(bytes) = self.media.files.get(file.name) {
                    *s = std::str::from_utf8(bytes)
                        .map_err(|_| "Invalid public file")?
                        .to_owned();
                }
            }
            self.select(&files::assemble(&sources)?, true, Files::new())?;
            Media::sync();
        }
        let mut missing = public(self.wheel(), false)?;
        missing.retain(|name, _| !self.media.files.contains_key(name));
        if self.media.publish(missing).is_err() && self.warning.is_empty() {
            self.warning = "Using saved settings. Check USB space and reconnect.".into();
        }
        Ok(())
    }
    fn stock(&mut self, reset: bool) -> Result<()> {
        let mut updates = public(&files::factory().wheel, true)?;
        for factory in FACTORY {
            let (profile, svg) = factory.unpack()?;
            let root = format!("remotes/{}", factory.id);
            let map = format!("{root}/profile.jsonc");
            let face = format!("{root}/face.svg");
            let old = self.media.files.get(&map);
            let art = self.media.files.get(&face);
            if reset || old.is_none() && art.is_none() {
                updates.insert(map, profile.into_bytes());
                updates.insert(face, svg.into_bytes());
            } else if old.map(Vec::as_slice) != Some(profile.as_bytes())
                || art.map(Vec::as_slice) != Some(svg.as_bytes())
            {
                println!("USB repair {}", factory.id);
            }
        }
        self.media.publish(updates)
    }
    /// Only the referenced public profiles are needed to check a restore.
    /// Keep private setup files and the drive itself on the room task.
    pub fn artwork(&self, choices: &Json) -> Result<Files> {
        let mut files = Files::new();
        for role in ROLES {
            if let Some(choice) = choices.get(role) {
                for leaf in ["profile.jsonc", "face.svg"] {
                    let path = format!("remotes/{}/{leaf}", choice["profile"].text());
                    let data = self.media.files.get(&path).ok_or(
                        "A remote is missing. Install its profile and face on this puck first.",
                    )?;
                    files.entry(path).or_insert_with(|| data.clone());
                }
            }
        }
        Ok(files)
    }

    pub fn prepare(
        choices: &Json,
        files: &Files,
        replacements: &Files,
        bank: Option<records::Bank>,
    ) -> Result<Vec<u8>> {
        let mut records = records::Records::default();
        let mut changed = bank.is_none();
        for (i, role) in ROLES.into_iter().enumerate() {
            let Some(choice) = choices.get(role) else {
                continue;
            };
            let source = |leaf: &str| -> Result<&str> {
                let path = format!("remotes/{}/{leaf}", choice["profile"].text());
                let bytes = replacements
                    .get(&path)
                    .or_else(|| files.get(&path))
                    .ok_or("Missing remote file")?;
                Ok(std::str::from_utf8(bytes).map_err(|_| "Invalid remote file")?)
            };
            records[i] = puck_storage::handsets::compile(
                role,
                choice,
                source("profile.jsonc")?,
                source("face.svg")?.into(),
            )?;
            if !changed {
                changed = records::record(&REMOTES, role, bank).as_ref().ok() != Some(&records[i]);
            }
        }
        if changed {
            records::pack(&records)
        } else {
            Ok(Vec::new())
        }
    }
    fn select(&mut self, candidate: &Json, review: bool, replacements: Files) -> Result<()> {
        let remotes = review || candidate["remotes"] != self.wheel()["remotes"];
        let mut w = self.storage.lock().unwrap();
        let pack = if remotes {
            Self::prepare(
                &candidate["remotes"],
                &self.media.files,
                &replacements,
                w.bank(),
            )?
        } else {
            Vec::new()
        };
        let modified = candidate != self.wheel() || !pack.is_empty();
        if modified {
            let proposal = wheel::proposal(candidate.clone(), &w.setup)?;
            let approval = w.review_key(&proposal, &pack, Review::Editor)?;
            let mut commit = Span::new("commit");
            w.commit(&proposal, &pack, &approval)?;
            commit.finish();
            let _reload = Span::new("reload");
            boot(&mut w);
            if !w.valid() || w.recovered() || w.document() != candidate {
                return Err("Cannot reload selected settings".into());
            }
            self.installed = w.installed.clone();
            if !remotes {
                self.generation += 1;
            }
        }
        drop(w);
        if remotes {
            self.recollect()?;
        }
        if !replacements.is_empty()
            && let Err(error) = self.repair(replacements)
        {
            if !modified {
                return Err(error);
            }
            self.warning = "Settings saved. Check the edited handset files on USB.".into();
        }
        Ok(())
    }
    fn repair(&mut self, changes: Files) -> Result<()> {
        #[cfg(feature = "board")]
        {
            let drive = crate::device::usb::Volume::mount(false)?;
            for name in changes.keys() {
                if let Some(id) = name
                    .strip_prefix("remotes/")
                    .and_then(|p| p.strip_suffix("/profile.jsonc"))
                {
                    drive.publish_handsets(true, Some(id))?;
                }
            }
        }
        self.media.publish(changes)
    }
    pub fn apply(&mut self, edited: &Json, replacements: Files) -> Result<()> {
        let edit = Edit::new(&self.installed, edited)?;
        self.install(edit, replacements)
    }
    pub fn install(&mut self, edit: Edit, replacements: Files) -> Result<()> {
        if !edit.matches(self.wheel()) {
            return Err("Settings changed".into());
        }
        if edit.next.wheel == self.installed.wheel && replacements.is_empty() {
            return Ok(());
        }
        let mut w = self.storage.lock().unwrap();
        if replacements.is_empty() && !edit.reload && w.bank().is_some() && !w.recovered() {
            let _commit = Span::new("editCommit");
            w.save_edit(&edit)?;
            self.installed = w.installed.clone();
            self.generation += 1;
            drop(w);
        } else {
            drop(w);
            self.select(&edit.next.wheel, !replacements.is_empty(), replacements)?;
        }
        let _write = Span::new("writeFiles");
        let changes = edit
            .writes
            .into_iter()
            .map(|(k, v)| (k.into(), v.into_bytes()))
            .collect();
        if self.media.publish(changes).is_err() {
            self.warning = "Settings saved. Check USB space and reconnect.".into();
        }
        Media::sync();
        Ok(())
    }
    pub fn assistant_files(&mut self, replace: bool) -> Result<()> {
        let mut files = Files::new();
        let roles = &self.installed.model.plan.roles;
        files.insert(
            account::EXAMPLE.into(),
            account::render(&Nvs, roles, true)?.into_bytes(),
        );
        if replace || !self.media.files.contains_key(account::LIVE) {
            files.insert(
                account::LIVE.into(),
                account::render(&Nvs, roles, false)?.into_bytes(),
            );
        }
        if replace || !self.media.files.contains_key(account::TOKEN_FILE) {
            files.insert(
                account::TOKEN_FILE.into(),
                account::TOKEN_TEMPLATE.as_bytes().to_vec(),
            );
        }
        self.media.publish(files)
    }
    // A physical board restarts after saving the request. Boot completes
    // or resumes it before opening any of the public settings.
    #[cfg(feature = "board")]
    pub fn restore(&mut self) -> Result<()> {
        self.storage.lock().unwrap().request_reset()?;
        crate::platform::task::restart()
    }
    #[cfg(feature = "emulator")]
    pub fn restore(&mut self) -> Result<()> {
        self.install_stock()
    }

    pub fn complete_reset(&mut self, request: reset::Pending) -> Result<()> {
        self.saved = Devices::open(&Nvs)?;
        self.fingerprint.clear();
        self.positions = Default::default();
        self.install_stock()?;
        self.assistant_files(true)?;
        #[cfg(feature = "board")]
        {
            // The active wheel and credentials are already reset. A full
            // drive must not trap the next boot in a permanent reset loop.
            // USB always prepares its entry files again before sharing.
            if crate::device::usb::Volume::mount(true)
                .and_then(|drive| drive.restore_files(&self.storage.lock().unwrap()))
                .is_err()
            {
                self.warning = "Puck reset. Check the USB drive before using it.".into();
            }
        }
        #[cfg(feature = "emulator")]
        {
            let mut form = Files::new();
            form.insert(
                puck_storage::drive::WIFI_FILE.into(),
                puck_profiles::wifi::FORM.as_bytes().to_vec(),
            );
            self.media.publish(form)?;
        }
        request.complete(&Nvs)?;
        Media::sync();
        Ok(())
    }

    fn install_stock(&mut self) -> Result<()> {
        let mut w = self.storage.lock().unwrap();
        w.reset_stock()?;
        boot(&mut w);
        if !w.valid() || w.recovered() {
            return Err("Cannot reload defaults".into());
        }
        self.installed = w.installed.clone();
        drop(w);
        self.recollect()?;
        self.stock(true)?;
        self.warning.clear();
        let updates = public(self.wheel(), false)?;
        if self.media.publish(updates).is_err() {
            self.warning = "Defaults restored. Check USB space and reconnect.".into();
        }
        Media::sync();
        Ok(())
    }
    pub fn changed(&mut self) {
        self.generation += 1;
        self.positions
            .revise(u32::from_ne_bytes(crate::platform::random::bytes()).to_string());
    }
    pub fn recollect(&mut self) -> Result<()> {
        self.library.select(self.storage.lock().unwrap().bank())?;
        if self.positions.pending().is_none() {
            self.positions.load(self.saved.views());
        }
        self.changed();
        Ok(())
    }
    pub fn revision(&self) -> &str {
        self.positions.revision()
    }
    pub fn flush(&mut self) {
        if let Some(record) = self.positions.pending()
            && self.saved.save_views(&Nvs, record.clone()).is_ok()
        {
            self.positions.saved();
            Media::sync();
        }
    }
}
