//! The public volume holds proposed files. Approval and recovery live in
//! NVS and the two handset banks. Never export private records or entropy.
#[cfg(feature = "emulator")]
use super::Nvs;
use super::Station;
#[cfg(feature = "emulator")]
use super::cable;
#[cfg(feature = "emulator")]
use crate::device::emulator;
#[cfg(feature = "board")]
use crate::device::usb::Volume;
use crate::prelude::*;
#[cfg(feature = "emulator")]
use puck_policy::documents::FILES;
use puck_profiles::Secret;
#[cfg(feature = "emulator")]
use puck_profiles::{Record, Store};
#[cfg(feature = "emulator")]
use puck_storage::records::checksum;
#[cfg(feature = "board")]
use puck_storage::records::{DRAWING, MAP};
#[cfg(feature = "emulator")]
const PENDING: Record = Record::blob("puck", "usb_unwritten", 4096);

pub type Files = BTreeMap<String, Vec<u8>>;
pub struct Media {
    pub station: Station,
    pub bars: Option<u8>,
    pub login_seed: Option<Secret<[u8; 20]>>,
    pub files: Files,
    #[cfg(feature = "emulator")]
    stale: BTreeMap<String, String>,
    #[cfg(feature = "emulator")]
    pub ir_index: std::sync::Arc<Option<Vec<u8>>>,
    #[cfg(feature = "board")]
    pub radio: puck_policy::network::Association,
    #[cfg(feature = "board")]
    pub clock: puck_policy::network::ClockStart,
}

impl Media {
    #[cfg(feature = "board")]
    pub fn mount() -> Result<Self> {
        // SAFETY: board startup reserves SAR for the system RNG once,
        // before starting any workers. The external radio does not use SAR.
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
            bars: None,
            files,
            login_seed: Some(Secret::new(crate::platform::random::bytes())),
            radio: super::wireless::start(),
            clock: Default::default(),
        })
    }

    #[cfg(feature = "emulator")]
    pub fn mount() -> Result<Self> {
        let bytes = cable::boot_window()?;
        let boot = emulator::Boot::parse(&bytes)?;
        cable::start(&boot)?;
        let mut files = boot.files;
        // The emulator remounts the virtual USB volume at each boot.
        // Give the worker a weak mount handle and avoid a second pack copy.
        let ir_index = std::sync::Arc::new(files.remove("ir/index.bin"));
        let mut result = Self {
            station: boot.station,
            bars: boot.bars,
            files,
            ir_index,
            login_seed: Some(boot.random),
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
        let success = emulator::export(changes).is_some_and(|bytes| cable::transfer(&bytes));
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
