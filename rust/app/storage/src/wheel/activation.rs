//! Agreement between the reviewed public wheel, the optional replacement
//! artwork bank, and the one NVS write that activates both.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Review {
    Editor,
    Usb,
}
/// Private, single-generation receipt. It cannot be constructed from
/// request fields or serialized to the public volume.
#[derive(Clone, PartialEq, Eq)]
pub struct Approval {
    generation: u64,
    selection: Option<BankSelection>,
    baseline: String,
    document: String,
    pack: String,
}

enum Save<'a> {
    Reviewed { text: &'a str, pack: &'a [u8] },
    Local,
    Restore { pack: &'a [u8] },
}

impl Save<'_> {
    fn pack(&self) -> &[u8] {
        match self {
            Self::Reviewed { pack, .. } | Self::Restore { pack } => pack,
            Self::Local => &[],
        }
    }
}

impl<S: Storage> Wheel<S> {
    fn current(&self) -> Result<()> {
        let active = read(&self.storage, CURRENT, &mut false)?;
        if checksum(active)? != *self.displaced.as_ref().unwrap_or(&self.baseline) {
            return Err(STALE.into());
        }
        if self.repair && !read(&self.storage, PREVIOUS, &mut false)?.is_empty() {
            return Err(STALE.into());
        }
        if self.recovered()
            && checksum(read(&self.storage, PREVIOUS, &mut false)?)? != self.baseline
        {
            return Err(STALE.into());
        }
        if let Some(selection) = &self.selection
            && !selection.matches(self.flash.as_ref())?
        {
            return Err(STALE.into());
        }
        Ok(())
    }
    pub(super) fn protect_recovered(&mut self) -> Result<()> {
        if self.recovered() {
            self.current()?;
            let prior = read(&self.storage, PREVIOUS, &mut false)?;
            if checksum(&prior)? != self.baseline {
                return Err(STALE.into());
            }
            write(&self.storage, CURRENT, &prior)?;
            self.displaced = None;
        }
        Ok(())
    }
    pub fn review_key(&self, text: &str, pack: &[u8], source: Review) -> Result<Approval> {
        if !(self.valid() || self.repair && source == Review::Usb)
            || text.is_empty()
            || text.len() > MAX_RECORD
            || pack.len() > records::BANK
        {
            return Err("Settings unavailable".into());
        }
        let (doc, _) = decode(config::local(text, false)?)?;
        // Reject invalid role references before issuing an approval, even
        // when a caller supplies an already assembled candidate.
        Installed::new(&doc)?;
        self.approval(text, pack)
    }
    fn approval(&self, text: &str, pack: &[u8]) -> Result<Approval> {
        if !self.valid() && !self.repair {
            return Err("Settings unavailable".into());
        }
        self.current()?;
        Ok(Approval {
            generation: self.revision,
            selection: self.selection.clone(),
            baseline: self.baseline.clone(),
            document: checksum(text)?,
            pack: checksum(pack)?,
        })
    }

    pub fn commit(&mut self, text: &str, pack: &[u8], approval: &Approval) -> Result<()> {
        // The reviewed bytes cannot change during this borrow. External
        // storage can, so we recheck it before each destructive step.
        if approval.generation != self.revision || approval != &self.approval(text, pack)? {
            return Err(STALE.into());
        }
        let document = config::local(text, false)?;
        self.persist(document, Save::Reviewed { text, pack })
    }

    pub(super) fn save_installed(&mut self, installed: &Installed) -> Result<()> {
        if !self.valid() {
            return Err("Settings unavailable".into());
        }
        self.current()?;
        let mut document = (*installed.wheel).clone();
        self.setup.store(&mut document)?;
        self.persist(document, Save::Local)?;
        self.active = true;
        Ok(())
    }

    pub(super) fn restore_stock(&mut self) -> Result<()> {
        let defaults = &files::factory().wheel;
        let pack = handsets::factory_pack(&defaults["remotes"])?;
        self.persist((**defaults).clone(), Save::Restore { pack: &pack })
    }

    fn check_storage(&self, save: &Save<'_>) -> Result<()> {
        // A factory restore is explicitly allowed to replace an unreadable wheel.
        if matches!(save, Save::Restore { .. }) {
            Ok(())
        } else {
            self.current()
        }
    }

    fn stage(&mut self, save: &Save<'_>, bank: Bank, choices: &Json) -> Result<()> {
        let pack = save.pack();
        records::review(pack, choices)?;
        self.check_storage(save)?;
        if self.recovered() {
            self.protect_recovered()?;
        } else if matches!(save, Save::Reviewed { .. }) && self.selection.is_some() {
            let prior = read(&self.storage, CURRENT, &mut false)?;
            if checksum(&prior)? != self.baseline {
                return Err(STALE.into());
            }
            write(&self.storage, PREVIOUS, &prior)?;
        }
        self.check_storage(save)?;
        records::write_verified(self.flash.as_ref(), bank, pack)?;
        self.storage.report(Event::Verified(bank, pack.len()));
        Ok(())
    }

    fn persist(&mut self, mut doc: Json, save: Save<'_>) -> Result<()> {
        let next_revision = self.next_revision()?;
        if doc.contains(SELECTOR) {
            return Err("Reserved selector".into());
        }
        let text = match &save {
            Save::Reviewed { text, .. } => std::borrow::Cow::Borrowed(*text),
            Save::Local | Save::Restore { .. } => std::borrow::Cow::Owned(doc.to_string()),
        };
        if text.is_empty() || text.len() > MAX_RECORD {
            return Err("Invalid wheel size".into());
        }
        let pack = save.pack();
        let replacement = if pack.is_empty() {
            None
        } else {
            Some(BankSelection {
                bank: self.next(),
                digest: checksum(pack)?,
            })
        };
        let bytes = if let Some(selected) = replacement.as_ref().or(self.selection.as_ref()) {
            drop(text);
            doc[SELECTOR] = json!([selected.bank.number(), selected.digest]);
            doc.to_string()
        } else {
            text.into_owned()
        };
        if bytes.len() > STORAGE {
            return Err("Wheel too large".into());
        }
        let fingerprint = checksum(&bytes)?;
        if let Some(selected) = &replacement {
            self.stage(&save, selected.bank, &doc["remotes"])?;
        }
        // All earlier interruptions leave the old, complete bank selected.
        self.check_storage(&save)?;
        write(&self.storage, CURRENT, bytes.as_bytes())?;
        self.baseline = fingerprint;
        if let Some(selected) = replacement {
            self.selection = Some(selected);
        }
        self.displaced = None;
        self.repair = false;
        self.revision = next_revision;
        Ok(())
    }
}
