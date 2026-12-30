use super::{sdk::*, *};
use std::{ffi::CStr, ptr};

pub(super) struct Digest(Handle);
// SAFETY: PSA streaming contexts have one owner and are never shared.
unsafe impl Send for Digest {}
impl Digest {
    pub(super) fn new() -> Result<Self> {
        let ctx = unsafe { media_sha_begin() };
        if ctx.is_null() {
            Err("Hash unavailable".into())
        } else {
            Ok(Self(ctx))
        }
    }
    pub(super) fn write(&mut self, data: &[u8]) -> Result<()> {
        if unsafe { media_sha_write(self.0, data.as_ptr(), data.len()) } {
            Ok(())
        } else {
            Err("Hash failed".into())
        }
    }
    pub(super) fn finish(self) -> Result<[u8; 32]> {
        let mut out = [0; 32];
        if unsafe { media_sha_finish(self.0, out.as_mut_ptr()) } {
            Ok(out)
        } else {
            Err("Hash failed".into())
        }
    }
}
impl Drop for Digest {
    fn drop(&mut self) {
        unsafe {
            media_sha_drop(self.0);
        }
    }
}
#[derive(Default)]
pub struct Esp {
    active: Option<(u32, usize)>,
}
impl Esp {
    pub fn slot() -> String {
        let mut label = [0; 17];
        if unsafe { media_ota_slot(label.as_mut_ptr()) } {
            unsafe { CStr::from_ptr(label.as_ptr()) }
                .to_string_lossy()
                .into_owned()
        } else {
            "unknown".into()
        }
    }
    pub fn confirm() -> bool {
        unsafe { esp_ota_mark_app_valid_cancel_rollback() == 0 }
    }
}
impl Target for Esp {
    fn current(&self) -> Result<Identity> {
        let mut app = [0; PREFIX];
        // SAFETY: the adapter writes the app and release descriptors at
        // offsets checked at compile time against the image format.
        unsafe {
            media_ota_current(app.as_mut_ptr());
        }
        Identity::decode(&app)
    }
    fn pending(&self) -> bool {
        unsafe { media_ota_pending() }
    }
    fn chip(&self) -> (u16, u16) {
        let mut rev = 0;
        let chip = unsafe { media_ota_chip(&mut rev) };
        (chip, rev)
    }
    fn capacity(&self) -> usize {
        let mut bytes = 0;
        unsafe {
            media_ota_target(&mut bytes);
        }
        bytes
    }
    fn begin(&mut self, length: usize) -> Result<()> {
        let mut size = 0;
        let mut handle = 0;
        // SAFETY: ESP-IDF owns the static partition table. An OTA handle
        // remains private until consumed once by end or abort.
        let part = unsafe { media_ota_target(&mut size) };
        if self.active.is_some()
            || part.is_null()
            || length > size
            || unsafe { esp_ota_begin(part, length, &mut handle) } != 0
        {
            return Err("Cannot start update".into());
        }
        self.active = Some((handle, part as usize));
        Ok(())
    }
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let (handle, _) = self.active.ok_or("No update")?;
        if unsafe { esp_ota_write(handle, bytes.as_ptr(), bytes.len()) } == 0 {
            Ok(())
        } else {
            Err("Flash write failed".into())
        }
    }
    fn verify_and_select(&mut self) -> Result<()> {
        let (handle, part) = self.active.take().ok_or("No update")?;
        if unsafe { esp_ota_end(handle) } != 0
            || unsafe { esp_ota_set_boot_partition(ptr::with_exposed_provenance_mut(part)) } != 0
        {
            return Err("Verification failed".into());
        }
        Ok(())
    }
    fn abort(&mut self) {
        if let Some((handle, _)) = self.active.take() {
            unsafe {
                esp_ota_abort(handle);
            }
        }
    }
}
impl Drop for Esp {
    fn drop(&mut self) {
        self.abort();
    }
}
