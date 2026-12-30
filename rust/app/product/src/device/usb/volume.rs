use super::sdk::*;
use crate::prelude::*;
use puck_storage::drive::{Drive, Filesystem, Info};
use std::ffi::CString;
use std::path::Path;

pub struct Volume {
    drive: i32,
}
impl Volume {
    pub fn mount(provision: bool) -> Result<Drive<Self>> {
        use crate::platform::flash::Partition;
        use puck_storage::records::Flash;
        #[cfg(feature = "board")]
        super::link::check_storage()?;
        let part = Partition::named(c"update");
        let (raw, size, _) = part.locate().map_err(|_| "Drive unavailable")?;
        // SAFETY: locate returned the SDK's static partition descriptor.
        // Verification only reads its subtype and address.
        if size != 10 * 1024 * 1024 || !unsafe { media_fat_verify(raw, 0xc20000) } {
            return Err("Drive unavailable".into());
        }
        // Never let a failed FAT mount format an existing user volume.
        let mut erased = provision;
        if provision {
            let mut block = vec![0; 4096];
            for offset in (0..size).step_by(block.len()) {
                part.read(offset, &mut block)?;
                if block.iter().any(|b| *b != 255) {
                    erased = false;
                    break;
                }
            }
        }
        // SAFETY: the partition was verified above. Formatting is enabled only
        // after scanning the entire volume for erased flash.
        let drive = unsafe { media_fat_mount(erased) };
        if drive < 0 {
            return Err("Drive unavailable".into());
        }
        Ok(Drive::new(Self { drive }))
    }
    pub(crate) fn fat_path(&self, name: &str) -> Result<CString> {
        // SAFETY: the mounted drive belongs to self until Drop.
        let index = unsafe { ff_diskio_get_pdrv_wl(self.drive) };
        if index == 255 {
            return Err("Drive unavailable".into());
        }
        CString::new(format!("{index}:/{name}")).map_err(|_| "Invalid path".into())
    }
}

impl Filesystem for Volume {
    fn root(&self) -> &Path {
        Path::new("/drive")
    }

    #[cfg(feature = "ota")]
    fn published(&self, name: &str, body: &str, locked: bool) {
        println!(
            "OTA doc {name} {} {}",
            if locked { "ro" } else { "rw" },
            Json::from(body)
        );
    }
    fn info(&self, name: &str) -> Result<Option<Info>> {
        let mut size = 0;
        let path = self.fat_path(name)?;
        // SAFETY: the path is NUL-terminated. The adapter writes at most one size
        // before returning.
        match unsafe { media_fat_stat(path.as_ptr(), &mut size) } {
            -2 => Ok(None),
            -1 => Err("File unavailable".into()),
            flags => Ok(Some(Info {
                dir: flags & 1 != 0,
                locked: flags & 2 != 0,
                size,
            })),
        }
    }
    fn space(&self) -> Result<(usize, usize)> {
        let mut cluster = 0;
        let path = self.fat_path("")?;
        // SAFETY: the mounted path lives through the call and cluster receives one
        // writable size.
        let free = unsafe { media_fat_free(path.as_ptr(), &mut cluster) };
        if cluster == 0 {
            return Err("No drive capacity".into());
        }
        Ok((free, cluster))
    }
    fn lock(&self, name: &str, locked: bool) -> Result<()> {
        let path = self.fat_path(name)?;
        // SAFETY: the path belongs to this mounted drive and is terminated for
        // the duration of the call.
        if !unsafe { media_fat_lock(path.as_ptr(), locked) } {
            return Err("Cannot update file attributes".into());
        }
        Ok(())
    }
}
impl Drop for Volume {
    fn drop(&mut self) {
        // SAFETY: only a successful mount constructs a Volume and this is its only
        // unmount.
        unsafe { media_fat_unmount(self.drive) }
    }
}
