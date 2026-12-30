//! The public volume holds proposed files. Approval and recovery live in
//! NVS and the two handset banks. Never export private records or entropy.
use super::Station;
#[cfg(feature = "emulator")]
use super::cable;
#[cfg(feature = "emulator")]
use super::{LEASE, Nvs};
#[cfg(feature = "board")]
use crate::device::{
    records::{DRAWING, MAP},
    usb::Volume,
};
use crate::prelude::*;
#[cfg(feature = "emulator")]
use crate::{
    device::records::checksum,
    private::{Record, Store},
};
#[cfg(feature = "emulator")]
use puck_policy::documents::FILES;
#[cfg(feature = "emulator")]
const PENDING: Record = Record::blob("puck", "usb_unwritten", 4096);

pub type Files = BTreeMap<String, Vec<u8>>;
pub struct Media {
    pub station: Station,
    pub bars: i32,
    pub random: [u8; 20],
    pub files: Files,
    #[cfg(feature = "emulator")]
    stale: BTreeMap<String, String>,
    #[cfg(feature = "board")]
    pub radio: super::wireless::Radio,
}

impl Media {
    #[cfg(feature = "board")]
    pub fn mount() -> Result<Self> {
        // This P4 has no built-in radio. Reserve SAR for the system RNG.
        unsafe {
            super::sdk::bootloader_random_enable();
        }
        let mut files = Files::new();
        if let Ok(drive) = Volume::mount(true)
            && let Ok(entries) = std::fs::read_dir(drive.path("remotes"))
        {
            for entry in entries.flatten().take(64) {
                if files.len() >= 64 {
                    break;
                }
                let Ok(id) = entry.file_name().into_string() else {
                    continue;
                };
                for (name, limit) in [("profile.jsonc", MAP), ("face.svg", DRAWING)] {
                    let path = format!("remotes/{id}/{name}");
                    if let Ok(bytes) = drive.read(&path, limit) {
                        files.insert(path, bytes.into_bytes());
                    }
                }
            }
        }
        Ok(Self {
            station: Station::default(),
            bars: -1,
            files,
            random: crate::admin::sdk::random(),
            radio: super::wireless::Radio::start(),
        })
    }

    #[cfg(feature = "emulator")]
    pub fn mount() -> Result<Self> {
        let bytes = cable::boot_window()?;
        let mut rest = bytes.as_slice();
        let wifi = Json::parse(cable::take(&mut rest)?).ok_or("Invalid virtual lease")?;
        let seed = cable::take(&mut rest)?;
        let random = cable::take(&mut rest)?
            .try_into()
            .map_err(|_| "Invalid virtual random bytes")?;
        let mut files = Files::new();
        while !rest.is_empty() {
            let name = std::str::from_utf8(cable::take(&mut rest)?)
                .map_err(|_| "Invalid virtual filename")?;
            let value = cable::take(&mut rest)?;
            files.entry(name.into()).or_insert_with(|| value.to_vec());
        }
        let bars = wifi["bars"].as_i64().unwrap_or(-1) as i32;
        let station = cable::start(&wifi, seed)?;
        *LEASE.lock().unwrap() = Some(station.clone());
        let mut result = Self {
            station,
            bars,
            files,
            random,
            stale: BTreeMap::new(),
        };
        // Skip only byte-identical files that failed to export on the last
        // boot. An intervening host edit must still receive normal review.
        if let Some(bytes) = Nvs.read(PENDING)? {
            let pending: BTreeMap<String, String> =
                serde_json::from_slice(&bytes).map_err(|_| "Invalid USB receipt")?;
            for file in FILES {
                if let Some(digest) = pending.get(file.name)
                    && let Some(raw) = result.files.get(file.name)
                    && checksum(raw)? == *digest
                {
                    result.stale.insert(file.name.into(), digest.clone());
                    result.files.remove(file.name);
                }
            }
            if pending.len() != result.stale.len() {
                result.receipt()?;
            }
        }
        Ok(result)
    }

    #[cfg(feature = "emulator")]
    fn receipt(&self) -> Result<()> {
        let pending = serde_json::to_vec(&self.stale).map_err(|_| "Failed USB receipt")?;
        Nvs.replace(PENDING, Some(&pending))
    }

    #[cfg(feature = "emulator")]
    fn write(&mut self, changes: &Files) -> Result<()> {
        let mut bytes = Vec::new();
        for (name, value) in changes {
            for field in [name.as_bytes(), value.as_slice()] {
                bytes.extend_from_slice(&(field.len() as u32).to_le_bytes());
                bytes.extend_from_slice(field);
            }
        }
        let success = bytes.len() <= cable::CAPACITY && cable::transfer(&bytes);
        let mut changed = false;
        for file in FILES {
            if !changes.contains_key(file.name) {
                continue;
            }
            if success {
                changed |= self.stale.remove(file.name).is_some();
            } else if let Some(old) = self.files.get(file.name) {
                self.stale.insert(file.name.into(), checksum(old)?);
                changed = true;
            }
        }
        if changed {
            self.receipt()?;
        }
        if !success {
            return Err("Cannot update USB settings".into());
        }
        Ok(())
    }
    pub fn publish(&mut self, mut changes: Files) -> Result<()> {
        changes.retain(|name, value| self.files.get(name) != Some(value));
        if changes.is_empty() {
            return Ok(());
        }
        // Physical USB exports happen in the maintenance worker at handoff.
        #[cfg(feature = "emulator")]
        self.write(&changes)?;
        self.files.extend(changes);
        Ok(())
    }
    pub fn sync() {
        #[cfg(feature = "emulator")]
        println!("FLASH sync");
    }
}
