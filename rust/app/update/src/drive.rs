//! Inspect a single file on a mounted drive. Re-open it after approval
//! and stage those exact bytes for the target's final verification.
use crate::{Result, Review, Source, Target, Writer};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};
impl<T: Target> Writer<T> {
    /// Inspect the single visible image without opening a flash writer.
    pub fn inspect_drive(
        &mut self,
        dir: &Path,
        progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<Option<Review>> {
        self.read_drive(dir, None, progress)
    }

    /// Re-read the approved drive image. Never replace a user's approval
    /// with a fresh review of a different file.
    pub fn stage_drive(
        &mut self,
        dir: &Path,
        approved: &Review,
        progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<()> {
        if approved.source != Source::Drive {
            return Err("Wrong update source".into());
        }
        self.read_drive(dir, Some(approved), progress)?;
        self.check_approval(approved)
    }

    fn read_drive(
        &mut self,
        dir: &Path,
        approved: Option<&Review>,
        mut progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<Option<Review>> {
        let mut file = None;
        for entry in fs::read_dir(dir).map_err(|_| "Cannot list drive")? {
            let item = entry.map_err(|_| "Cannot list drive")?;
            let path = item.path();
            if item.file_name().to_string_lossy().starts_with('.')
                || !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("bin"))
            {
                continue;
            }
            // FAT has no symbolic links. DirEntry::file_type calls lstat,
            // which is unavailable in IDF's VFS. Preserve the no-follow
            // check for host directories.
            #[cfg(target_os = "espidf")]
            let kind = fs::metadata(&path).map(|s| s.file_type());
            #[cfg(not(target_os = "espidf"))]
            let kind = item.file_type();
            if !kind.map_err(|_| "Cannot list drive")?.is_file() {
                continue;
            }
            if file.replace(path).is_some() {
                return Err("Need one .bin file".into());
            }
        }
        let Some(path) = file else {
            return if approved.is_none() {
                Ok(None)
            } else {
                Err("Need one .bin file".into())
            };
        };
        let mut f = File::open(path).map_err(|_| "Cannot open file")?;
        let length = usize::try_from(f.metadata().map_err(|_| "Incomplete file")?.len())
            .map_err(|_| "Invalid size")?;
        if length == 0 {
            return Err("Incomplete file".into());
        }
        if approved.is_some_and(|a| a.file.length != length) {
            return Err("File changed".into());
        }
        if approved.is_some() {
            self.begin(length, Source::Drive)?;
        } else {
            self.preview(length)?;
        }
        let mut data = vec![0; 4096];
        let result = (|| {
            loop {
                let n = f.read(&mut data).map_err(|_| "Cannot read file")?;
                if n == 0 {
                    break;
                }
                self.write(&data[..n])?;
                progress(self.received(), length)?;
            }
            self.complete().map(Some)
        })();
        if result.is_err() {
            self.abort();
        }
        result
    }
}
