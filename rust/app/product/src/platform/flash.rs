//! Bounds check the byte range before erasing anything. The SDK
//! partition table remains valid for the lifetime of the firmware.
use super::sdk::*;
use crate::prelude::*;
use puck_storage::records::Flash;
use std::ffi::CStr;

pub struct Partition(&'static CStr);
pub const REMOTES: Partition = Partition(c"remotes");
impl Partition {
    pub const fn named(name: &'static CStr) -> Self {
        Self(name)
    }
    pub(crate) fn locate(&self) -> Result<(Handle, usize, usize)> {
        let mut limits = [0; 2];
        // SAFETY: NUL-terminated label and exactly two output positions.
        let part = unsafe { media_data_partition(self.0.as_ptr(), limits.as_mut_ptr()) };
        if part.is_null() || limits.contains(&0) {
            Err("Partition unavailable".into())
        } else {
            Ok((part, limits[0], limits[1]))
        }
    }
}
impl Flash for Partition {
    fn size(&self) -> Result<usize> {
        self.locate().map(|(_, n, _)| n)
    }
    fn read(&self, offset: usize, data: &mut [u8]) -> Result<()> {
        let (part, size, _) = self.locate()?;
        if offset > size || data.len() > size - offset {
            return Err("Partition read failed".into());
        }
        // SAFETY: checked the complete range and the SDK writes only to
        // the exclusive destination for the duration of this call.
        if unsafe { esp_partition_read(part, offset, data.as_mut_ptr(), data.len()) } != 0 {
            return Err("Partition read failed".into());
        }
        Ok(())
    }
    fn replace(&self, offset: usize, data: &[u8]) -> Result<()> {
        let (part, size, block) = self.locate()?;
        let erase = data
            .len()
            .div_ceil(block)
            .checked_mul(block)
            .ok_or("Invalid erase size")?;
        if data.is_empty()
            || !offset.is_multiple_of(block)
            || offset > size
            || erase > size - offset
        {
            return Err("Invalid partition range".into());
        }
        // SAFETY: aligned erase range covers the source length and remains
        // inside this data partition. Only the storage owner calls replace.
        if unsafe { esp_partition_erase_range(part, offset, erase) } != 0 {
            return Err("Partition write failed".into());
        }
        // SAFETY: the slice fits in the erased range and stays live until
        // the synchronous write finishes.
        if unsafe { esp_partition_write(part, offset, data.as_ptr(), data.len()) } != 0 {
            return Err("Partition write failed".into());
        }
        Ok(())
    }
}
