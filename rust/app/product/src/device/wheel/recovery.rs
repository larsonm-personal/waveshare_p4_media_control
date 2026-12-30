//! Reopen a saved selection, fall back to the last complete wheel or
//! finish an interrupted user-requested factory restore.
use super::*;

impl<S: Storage> Wheel<S> {
    fn open(&mut self, record: &[u8]) -> Result<()> {
        let mut doc = config::local(record, false)?;
        let (bank, digest) = selector(&doc)?;
        if bank >= 0 && checksum(records::installed(self.flash.as_ref(), bank)?)? != digest {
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
        self.bank = bank;
        self.digest = digest;
        self.active = true;
        Ok(())
    }
    pub fn boot(&mut self, restore: impl FnOnce() -> Result<()>) {
        self.revision = self.revision.saturating_add(1);
        self.bank = -1;
        self.active = false;
        self.installed = files::factory().clone();
        self.setup = setup::factory().clone();
        self.digest.clear();
        self.displaced = None;
        self.repair = false;
        self.healthy = false;
        self.lighting.clear();
        let mut lost = false;
        let mut initial = read(&self.storage, CURRENT, &mut lost);
        self.reset_failed = self.resume_reset(&mut initial, restore).is_err();
        let present = initial.is_ok();
        let raw = initial.unwrap_or_default();
        self.bank = -1;
        self.healthy = self.recover(&raw, present, lost).unwrap_or(false);
        if !self.healthy {
            self.bank = -1;
            self.active = false;
            self.digest.clear();
            self.installed = files::factory().clone();
            self.setup = setup::factory().clone();
            println!("OTA wheel invalid");
        } else if self.active {
            if self.bank >= 0 {
                println!("Remote pack active {}", self.bank);
            }
            println!("OTA wheel restored");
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
            println!("OTA wheel recovered previous approval");
            return Ok(true);
        }
        self.repair = lost && !self.reset_failed && prior.is_empty();
        Ok(present && raw.is_empty() && prior.is_empty())
    }
    pub fn request_reset(&mut self) -> Result<()> {
        self.protect_recovered()?;
        self.storage.replace(REQUEST, Some(&[self.next() as u8]))?;
        println!("OTA defaults requested");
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
            let target = i32::from(*target);
            if target > 1 {
                return Err("Bad restore target".into());
            }
            if let Ok(data) = initial
                && !data.is_empty()
            {
                self.bank = config::local(data, false)
                    .ok()
                    .and_then(|doc| selector(&doc).ok())
                    .map_or(-1, |s| s.0);
            }
            if self.bank != target {
                if target != self.next() {
                    return Err("Restore bank changed".into());
                }
                self.reset_stock()?;
                *initial = read(&self.storage, CURRENT, &mut false);
                let data = initial.as_ref().map_err(|_| "Wheel unavailable")?;
                if selector(&config::local(data, false)?)?.0 != target {
                    return Err("Restore failed".into());
                }
            }
            println!("OTA wheel cleared");
            self.forget_old()?;
            restore()
        })();
        self.storage.replace(REQUEST, None)?;
        println!(
            "{}",
            if result.is_ok() {
                "OTA defaults restored"
            } else {
                "OTA defaults incomplete"
            }
        );
        result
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
