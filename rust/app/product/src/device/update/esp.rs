use super::sdk::*;
use puck_update::{Identity, ImageDigest, PREFIX, Result, Target};
use std::{
    ffi::{CStr, c_void},
    ptr::NonNull,
};

pub struct Digest(NonNull<c_void>);
// SAFETY: PSA streaming contexts have one owner and are never shared.
unsafe impl Send for Digest {}
impl ImageDigest for Digest {
    fn new() -> Result<Self> {
        // A non-null result transfers one initialized operation.
        NonNull::new(media_sha_begin())
            .map(Self)
            .ok_or_else(|| "Hash unavailable".into())
    }
    fn write(&mut self, data: &[u8]) -> Result<()> {
        // SAFETY: the context is exclusively borrowed and PSA consumes the slice
        // before returning.
        if unsafe { media_sha_write(self.0.as_ptr(), data.as_ptr(), data.len()) } {
            Ok(())
        } else {
            Err("Hash failed".into())
        }
    }
    fn snapshot(&self) -> Result<[u8; 32]> {
        let mut out = [0; 32];
        // SAFETY: PSA reads this live context and finalizes a private copy
        // into the 32-byte output buffer before returning.
        if unsafe { media_sha_snapshot(self.0.as_ptr(), out.as_mut_ptr()) } {
            Ok(out)
        } else {
            Err("Hash failed".into())
        }
    }
    fn finish(self) -> Result<[u8; 32]> {
        let mut out = [0; 32];
        // SAFETY: this consumes the sole active operation. PSA writes at most one
        // 32-byte digest.
        if unsafe { media_sha_finish(self.0.as_ptr(), out.as_mut_ptr()) } {
            Ok(out)
        } else {
            Err("Hash failed".into())
        }
    }
}
impl Drop for Digest {
    fn drop(&mut self) {
        // SAFETY: only Drop releases this allocation, including after a failed or
        // finished operation.
        unsafe { media_sha_drop(self.0.as_ptr()) }
    }
}
/// One writer owns this OTA operation. The SDK owns the immutable
/// partition descriptor for the lifetime of the running firmware.
struct FlashWrite {
    handle: u32,
    partition: NonNull<c_void>,
}

// SAFETY: An OTA operation can move with its exclusive writer between
// the transport and review tasks. Neither task may access it concurrently.
// The descriptor belongs to the static IDF partition table.
unsafe impl Send for FlashWrite {}

#[derive(Default)]
pub struct Esp {
    active: Option<FlashWrite>,
}
impl Esp {
    fn target() -> Option<(NonNull<c_void>, usize)> {
        let mut size = 0;
        // SAFETY: the adapter fills one size and returns a pointer into
        // the immutable IDF partition table, or null if no slot is free.
        let partition = NonNull::new(unsafe { media_ota_target(&mut size) })?;
        Some((partition, size))
    }

    pub fn slot() -> String {
        let mut label = [0u8; 17];
        // SAFETY: The adapter writes at most 16 characters and a terminator.
        if unsafe { media_ota_slot(label.as_mut_ptr().cast()) }
            && let Ok(slot) = CStr::from_bytes_until_nul(&label)
        {
            return slot.to_string_lossy().into_owned();
        }
        "unknown".into()
    }
    pub fn confirm() -> bool {
        esp_ota_mark_app_valid_cancel_rollback() == 0
    }
}
impl Target for Esp {
    type Digest = Digest;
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
        media_ota_pending()
    }
    fn chip(&self) -> (u16, u16) {
        let mut rev = 0;
        // SAFETY: the adapter writes a single revision to the supplied u16.
        let chip = unsafe { media_ota_chip(&mut rev) };
        (chip, rev)
    }
    fn capacity(&self) -> usize {
        Self::target().map_or(0, |(_, size)| size)
    }
    fn begin(&mut self, length: usize) -> Result<()> {
        let (partition, size) = Self::target().ok_or("Cannot start update")?;
        if self.active.is_some() || length > size {
            return Err("Cannot start update".into());
        }
        let mut handle = 0;
        // SAFETY: the selected slot is large enough and the output handle
        // remains private until consumed by end or abort.
        if unsafe { esp_ota_begin(partition.as_ptr(), length, &mut handle) } != 0 {
            return Err("Cannot start update".into());
        }
        self.active = Some(FlashWrite { handle, partition });
        Ok(())
    }
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let writer = self.active.as_ref().ok_or("No update")?;
        // SAFETY: the writer is active and IDF reads exactly this slice
        // synchronously.
        if unsafe { esp_ota_write(writer.handle, bytes.as_ptr(), bytes.len()) } == 0 {
            Ok(())
        } else {
            Err("Flash write failed".into())
        }
    }
    fn verify_and_select(&mut self) -> Result<()> {
        let writer = self.active.take().ok_or("No update")?;
        // SAFETY: end consumes the handle even if verification fails.
        if unsafe { esp_ota_end(writer.handle) } != 0 {
            return Err("Verification failed".into());
        }
        // SAFETY: this static descriptor is the slot verified by end above.
        if unsafe { esp_ota_set_boot_partition(writer.partition.as_ptr()) } != 0 {
            return Err("Verification failed".into());
        }
        Ok(())
    }
    fn abort(&mut self) {
        if let Some(writer) = self.active.take() {
            // SAFETY: taking the live operation prevents a second abort or end.
            unsafe { esp_ota_abort(writer.handle) };
        }
    }
}
impl Drop for Esp {
    fn drop(&mut self) {
        self.abort();
    }
}
