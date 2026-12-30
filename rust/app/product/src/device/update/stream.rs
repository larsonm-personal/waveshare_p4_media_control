use super::*;
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

#[cfg(not(target_os = "espidf"))]
struct Digest(sha2::Sha256);
#[cfg(not(target_os = "espidf"))]
impl Digest {
    fn new() -> Result<Self> {
        Ok(Self(Default::default()))
    }
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        use sha2::Digest;
        self.0.update(bytes);
        Ok(())
    }
    fn finish(self) -> Result<[u8; 32]> {
        use sha2::Digest;
        Ok(self.0.finalize().into())
    }
}
#[cfg(target_os = "espidf")]
use super::esp::Digest;

pub trait Target {
    fn current(&self) -> Result<Identity>;
    fn chip(&self) -> (u16, u16);
    fn capacity(&self) -> usize;
    fn pending(&self) -> bool;
    fn begin(&mut self, bytes: usize) -> Result<()>;
    fn write(&mut self, data: &[u8]) -> Result<()>;
    fn verify_and_select(&mut self) -> Result<()>;
    fn abort(&mut self);
}
struct Reading {
    header: [u8; PREFIX],
    image: Option<(Identity, &'static str)>,
    hash: Digest,
    length: usize,
    preview: bool,
}
enum Stage {
    Idle,
    Receiving(Box<Reading>),
    Staged(Box<Offer>),
}
pub struct Writer<T: Target> {
    target: T,
    stage: Stage,
    count: usize,
}
impl<T: Target> Drop for Writer<T> {
    fn drop(&mut self) {
        self.abort();
    }
}
impl<T: Target> Writer<T> {
    pub fn new(target: T) -> Self {
        Self {
            target,
            stage: Stage::Idle,
            count: 0,
        }
    }
    pub fn target(&self) -> &T {
        &self.target
    }
    pub fn received(&self) -> usize {
        self.count
    }
    pub fn abort(&mut self) {
        self.stage = Stage::Idle;
        self.target.abort();
    }
    pub fn begin(&mut self, length: usize, preview: bool) -> Result<()> {
        if !matches!(self.stage, Stage::Idle) || self.target.pending() {
            return Err("Busy".into());
        }
        self.count = 0;
        if !(PREFIX..=self.target.capacity()).contains(&length) {
            return Err("Invalid size".into());
        }
        self.stage = Stage::Receiving(Box::new(Reading {
            header: [0; PREFIX],
            image: None,
            hash: Digest::new()?,
            length,
            preview,
        }));
        Ok(())
    }
    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        let r = self.feed(data);
        if r.is_err() {
            self.abort();
        }
        r
    }
    fn feed(&mut self, mut data: &[u8]) -> Result<()> {
        let Stage::Receiving(stream) = &mut self.stage else {
            return Err("Length mismatch".into());
        };
        if data.len() > stream.length - self.count {
            return Err("Length mismatch".into());
        }
        stream.hash.write(data)?;
        let total = self.count + data.len();
        if self.count < PREFIX {
            let n = (PREFIX - self.count).min(data.len());
            stream.header[self.count..self.count + n].copy_from_slice(&data[..n]);
            data = &data[n..];
            if total >= PREFIX {
                let (chip, revision) = self.target.chip();
                stream.image = Some(self.target.current()?.inspect(
                    &stream.header,
                    chip,
                    revision,
                )?);
                if !stream.preview {
                    self.target.begin(stream.length)?;
                    self.target.write(&stream.header)?;
                }
            }
        }
        if !stream.preview && !data.is_empty() {
            self.target.write(data)?;
        }
        self.count = total;
        Ok(())
    }
    pub fn complete(&mut self, source: Source) -> Result<Review> {
        let r = self.finish(source);
        if r.is_err() {
            self.abort();
        }
        r
    }
    fn finish(&mut self, source: Source) -> Result<Review> {
        let Stage::Receiving(stream) = std::mem::replace(&mut self.stage, Stage::Idle) else {
            return Err("Length mismatch".into());
        };
        if self.count != stream.length {
            return Err("Length mismatch".into());
        }
        let (image, kind) = stream.image.ok_or("Length mismatch")?;
        let file = Offer {
            image,
            length: self.count,
            kind,
            digest: stream.hash.finish()?,
        };
        let current = self.target.current()?;
        if !stream.preview {
            self.stage = Stage::Staged(Box::new(file.clone()));
        }
        Ok(Review {
            source,
            current,
            file,
        })
    }
    /// Called only by the local review action after the operator approves.
    pub fn install(&mut self, review: &Review) -> Result<()> {
        if !matches!(&self.stage,Stage::Staged(s) if (s.length,s.digest)==(review.file.length,review.file.digest))
        {
            self.abort();
            return Err("File changed".into());
        }
        self.stage = Stage::Idle;
        let r = self.target.verify_and_select();
        if r.is_err() {
            self.abort();
        }
        r
    }
    pub fn from_drive(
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
        self.begin(length, approved.is_none())?;
        let mut data = vec![0; 4096];
        let result = (|| {
            loop {
                let n = f.read(&mut data).map_err(|_| "Cannot read file")?;
                if n == 0 {
                    break;
                }
                self.write(&data[..n])?;
                progress(self.count, length)?;
            }
            self.complete(Source::Drive).map(Some)
        })();
        if result.is_err() {
            self.abort();
        }
        result
    }
}
