//! Read-only experiment for a separate USB stick. The host supplies mount
//! events and keeps the filesystem alive until the reader has returned.
use crate::{Identity, ImageDigest, Result, Review, Target, Writer};
use std::{
    marker::PhantomData,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

/// One insertion, even when the host reuses the same directory.
pub struct StickMount {
    directory: PathBuf,
    removed: AtomicBool,
}

pub struct StickPreview<'a> {
    mount: &'a StickMount,
    review: Review,
}

impl StickMount {
    /// Mount notification alone does no I/O. Create a fresh object on reinsertion.
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            removed: AtomicBool::new(false),
        }
    }

    /// Call from the disconnect handler before unmounting or reusing the path.
    pub fn remove(&self) {
        self.removed.store(true, Ordering::Release);
    }

    fn check(&self) -> Result<()> {
        if self.removed.load(Ordering::Acquire) {
            return Err("Stick removed".into());
        }
        Ok(())
    }

    /// Start only on a local request. The caller can cancel via progress.
    pub fn preview<D: ImageDigest>(
        &self,
        running: Identity,
        revision: u16,
        mut progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<StickPreview<'_>> {
        self.check()?;
        let mut reader = Writer::new(ReadOnly::<D> {
            running,
            revision,
            digest: PhantomData,
        });
        let result = reader.inspect_drive(&self.directory, |n, total| {
            self.check()?;
            progress(n, total)?;
            self.check()
        });
        // Removal can also arrive during directory traversal, EOF or hashing.
        self.check()?;
        let review = result?.ok_or("No visible .bin file")?;
        Ok(StickPreview {
            mount: self,
            review,
        })
    }
}

impl StickPreview<'_> {
    /// Query at display time. A snapshot is not an approval to stage a file.
    pub fn describe(&self) -> Result<serde_json::Value> {
        self.mount.check()?;
        let description = self.review.describe();
        self.mount.check()?;
        Ok(description)
    }
}

struct ReadOnly<D> {
    digest: PhantomData<D>,
    running: Identity,
    revision: u16,
}

impl<D: ImageDigest> Target for ReadOnly<D> {
    type Digest = D;
    fn current(&self) -> Result<Identity> {
        Ok(self.running.clone())
    }
    fn chip(&self) -> (u16, u16) {
        (0x12, self.revision)
    }
    fn capacity(&self) -> usize {
        6 * 1024 * 1024
    }
    fn pending(&self) -> bool {
        false
    }
    fn begin(&mut self, _: usize) -> Result<()> {
        Err("Read-only preview".into())
    }
    fn write(&mut self, _: &[u8]) -> Result<()> {
        Err("Read-only preview".into())
    }
    fn verify_and_select(&mut self) -> Result<()> {
        Err("Read-only preview".into())
    }
    fn abort(&mut self) {}
}
