//! Reopen a saved selection, fall back to the last complete wheel or
//! finish an interrupted user-requested factory restore.
use super::*;

impl<S: Storage> Wheel<S> {
    fn open(&mut self, record: &[u8]) -> Result<()> {
        let mut doc = config::local(record, false)?;
        let selection = selector(&doc)?;
        if let Some(saved) = &selection
            && !saved.matches(self.flash.as_ref())?
        {
            return Err("Remote bank damaged".into());
        }
        remove(&mut doc, SELECTOR);
        let (doc, layout) = decode(doc)?;
        let model = Config::parse(&doc)?;
        self.installed = Installed {
            wheel: Arc::new(doc),
            model: Arc::new(model),
        };
        self.setup = layout;
        self.selection = selection;
        self.active = true;
        Ok(())
    }
    pub fn boot(&mut self, restore: impl FnOnce() -> Result<()>) {
        self.revision = self.revision.saturating_add(1);
        self.selection = None;
        self.active = false;
        self.installed = files::factory().clone();
        self.setup = setup::factory().clone();
        self.displaced = None;
        self.repair = false;
        self.healthy = false;
        self.lighting.clear();
        let mut lost = false;
        let mut initial = read(&self.storage, CURRENT, &mut lost);
        self.reset_failed = self.resume_reset(&mut initial, restore).is_err();
        let present = initial.is_ok();
        let raw = initial.unwrap_or_default();
        self.selection = None;
        self.healthy = self.recover(&raw, present, lost).unwrap_or(false);
        if !self.healthy {
            self.selection = None;
            self.active = false;
            self.installed = files::factory().clone();
            self.setup = setup::factory().clone();
            self.storage.report(Event::Invalid);
        } else if self.active {
            if let Some(bank) = self.bank() {
                self.storage.report(Event::Active(bank));
            }
            self.storage.report(Event::Restored);
        }
        if !self.active {
            let mut s = self.installed.model.policy;
            if load_display(&self.storage, &mut s).unwrap_or(false) {
                merge(
                    &mut Arc::make_mut(&mut self.installed.wheel)["display"],
                    settings::write(&s),
                );
                Arc::make_mut(&mut self.installed.model).policy = s;
            }
        }
        self.links();
    }
    fn recover(&mut self, raw: &[u8], present: bool, lost: bool) -> Result<bool> {
        self.baseline = checksum(raw)?;
        if present && !raw.is_empty() && self.open(raw).is_ok() {
            return Ok(true);
        }
        let prior = read(&self.storage, PREVIOUS, &mut false)?;
        if !prior.is_empty() && self.open(&prior).is_ok() {
            self.displaced = Some(std::mem::replace(&mut self.baseline, checksum(&prior)?));
            self.storage.report(Event::Recovered);
            return Ok(true);
        }
        self.repair = lost && !self.reset_failed && prior.is_empty();
        Ok(present && raw.is_empty() && prior.is_empty())
    }
    pub fn request_reset(&mut self) -> Result<()> {
        self.protect_recovered()?;
        self.storage
            .replace(REQUEST, Some(&[self.next().number()]))?;
        self.storage.report(Event::ResetRequested);
        Ok(())
    }
    fn resume_reset(
        &mut self,
        initial: &mut Result<Vec<u8>>,
        restore: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let Some(request) = self.storage.read(REQUEST)? else {
            return Ok(());
        };
        let result = (|| -> Result<()> {
            let [target] = request.as_slice() else {
                return Err("Bad restore request".into());
            };
            let target = Bank::from_number(u64::from(*target)).ok_or("Bad restore target")?;
            self.restore_bank(initial, target)?;
            self.storage.report(Event::Cleared);
            self.forget_old()?;
            restore()
        })();
        self.storage.replace(REQUEST, None)?;
        self.storage.report(if result.is_ok() {
            Event::ResetComplete
        } else {
            Event::ResetFailed
        });
        result
    }
    fn restore_bank(&mut self, initial: &mut Result<Vec<u8>>, target: Bank) -> Result<()> {
        // An unreadable store cannot tell us which bank is safe to erase.
        // A confirmed reset can still replace invalid settings we could read.
        let data = initial.as_ref().map_err(|_| "Wheel unavailable")?;
        if !data.is_empty()
            && let Ok(mut doc) = config::local(data, false)
            && let Ok(Some(saved)) = selector(&doc)
        {
            if saved.bank == target {
                // Power may have failed after activation. A bank number alone
                // cannot prove that this is the requested factory install.
                remove(&mut doc, SELECTOR);
                let defaults = &files::factory().wheel;
                if doc != **defaults
                    || saved.digest != checksum(handsets::factory_pack(&defaults["remotes"])?)?
                    || !saved.matches(self.flash.as_ref())?
                {
                    return Err("Restore failed".into());
                }
                return Ok(());
            }
            self.selection = Some(saved);
        }
        if target != self.next() {
            return Err("Restore bank changed".into());
        }
        self.restore_stock()?;
        *initial = read(&self.storage, CURRENT, &mut false);
        let data = initial.as_ref().map_err(|_| "Wheel unavailable")?;
        if checksum(data)? != self.baseline {
            return Err("Restore failed".into());
        }
        Ok(())
    }
    fn forget_old(&self) -> Result<()> {
        self.storage.update_record(PREVIOUS, None)?;
        self.storage.update_record(DISPLAY, None)
    }
    pub fn reset_stock(&mut self) -> Result<()> {
        self.restore_stock()?;
        self.forget_old()
    }
}
