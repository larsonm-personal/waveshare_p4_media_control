//! Inspect a single file on a mounted drive. Re-open it after approval
//! and stage those exact bytes for the target's final verification.
use crate::{Result, Review, Source, Target, Writer};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

// Match the single-block ESP-IDF release format in hardware/release/verify.py.
// This catches partial copies. Only the target authenticates the signed app.
const SECTOR: usize = 4096;
const SIGNATURE_BLOCK: usize = 1216;

// The RSA v2 block contains a digest of all preceding sectors, then
// key and signature data, a little-endian CRC32 and 16 padding bytes.
const CRC_OFFSET: usize = SIGNATURE_BLOCK - 20;

fn signature_sector(bytes: &[u8], digest: [u8; 32]) -> bool {
    bytes.starts_with(&[0xe7, 2, 0, 0])
        && bytes[4..36] == digest
        && bytes[CRC_OFFSET..CRC_OFFSET + 4] == crc32fast::hash(&bytes[..CRC_OFFSET]).to_le_bytes()
        && bytes[CRC_OFFSET + 4..SIGNATURE_BLOCK]
            .iter()
            .all(|&b| b == 0)
        && bytes[SIGNATURE_BLOCK..].iter().all(|&b| b == 0xff)
}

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
        if approved.is_some_and(|a| a.file.length != length) {
            return Err("File changed".into());
        }
        if length < 2 * SECTOR || !length.is_multiple_of(SECTOR) {
            return Err("Incomplete file".into());
        }
        if approved.is_some() {
            self.begin(length, Source::Drive)?;
        } else {
            self.preview(length)?;
        }
        let mut data = vec![0; SECTOR];
        let result = (|| {
            // Reuse the transfer buffer for the last sector. A short FAT
            // read can split a sector without ending the file.
            for offset in (0..length).step_by(SECTOR) {
                f.read_exact(&mut data).map_err(|e| match e.kind() {
                    std::io::ErrorKind::UnexpectedEof => "Incomplete file",
                    _ => "Cannot read file",
                })?;
                // An interrupted overwrite can leave a complete old trailer.
                // Check the payload before adding the trailer to the hash
                // shown for the entire file and bound to local approval.
                if offset + SECTOR == length && !signature_sector(&data, self.digest_so_far()?) {
                    return Err(if approved.is_some() {
                        "File changed"
                    } else {
                        "Incomplete file"
                    }
                    .into());
                }
                self.write(&data)?;
                progress(self.received(), length)?;
            }
            if f.read(&mut data[..1]).map_err(|_| "Cannot read file")? != 0 {
                return Err("File changed".into());
            }
            self.complete().map(Some)
        })();
        if result.is_err() {
            self.abort();
        }
        result
    }
}
