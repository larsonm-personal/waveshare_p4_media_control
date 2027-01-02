//! A writer owns its destination until successful install or abort.
use crate::{Change, Identity, Offer, PREFIX, Result, Review, Source};

/// Incremental SHA-256 supplied by the target. Dropping an unfinished
/// operation must release the underlying digest context.
pub trait ImageDigest: Sized {
    fn new() -> Result<Self>;
    fn write(&mut self, bytes: &[u8]) -> Result<()>;
    /// Digest the bytes so far without consuming the whole-file hash.
    fn snapshot(&self) -> Result<[u8; 32]>;
    fn finish(self) -> Result<[u8; 32]>;
}

pub trait Target {
    type Digest: ImageDigest;
    fn current(&self) -> Result<Identity>;
    fn chip(&self) -> (u16, u16);
    fn capacity(&self) -> usize;
    fn pending(&self) -> bool;
    fn begin(&mut self, bytes: usize) -> Result<()>;
    fn write(&mut self, data: &[u8]) -> Result<()>;
    /// Verify the entire image before selecting its boot partition.
    fn verify_and_select(&mut self) -> Result<()>;
    /// Idempotent, including after verification has consumed the handle.
    fn abort(&mut self);
}
#[derive(Clone, Copy)]
enum Transfer {
    Preview,
    Stage(Source),
}

struct Reading<D> {
    header: [u8; PREFIX],
    image: Option<(Identity, Change)>,
    hash: D,
    length: usize,
    transfer: Transfer,
}
/// Keep the exact approval binding without copying the image description.
#[derive(Eq, PartialEq)]
struct Receipt {
    source: Source,
    length: usize,
    digest: [u8; 32],
}
impl From<&Review> for Receipt {
    fn from(review: &Review) -> Self {
        Self {
            source: review.source,
            length: review.file.length,
            digest: review.file.digest,
        }
    }
}

enum Stage<D> {
    Idle,
    Receiving(Box<Reading<D>>),
    Staged(Receipt),
}
pub struct Writer<T: Target> {
    target: T,
    stage: Stage<T::Digest>,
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
    /// Previewing the removable drive cannot start a flash write.
    pub fn preview(&mut self, length: usize) -> Result<()> {
        self.start(length, Transfer::Preview)
    }

    pub fn begin(&mut self, length: usize, source: Source) -> Result<()> {
        self.start(length, Transfer::Stage(source))
    }

    fn start(&mut self, length: usize, transfer: Transfer) -> Result<()> {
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
            hash: T::Digest::new()?,
            length,
            transfer,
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
                if matches!(stream.transfer, Transfer::Stage(_)) {
                    self.target.begin(stream.length)?;
                    self.target.write(&stream.header)?;
                }
            }
        }
        if matches!(stream.transfer, Transfer::Stage(_)) && !data.is_empty() {
            self.target.write(data)?;
        }
        self.count = total;
        Ok(())
    }
    pub(super) fn digest_so_far(&self) -> Result<[u8; 32]> {
        let Stage::Receiving(stream) = &self.stage else {
            return Err("No active transfer".into());
        };
        stream.hash.snapshot()
    }
    pub fn complete(&mut self) -> Result<Review> {
        let r = self.finish();
        if r.is_err() {
            self.abort();
        }
        r
    }
    fn finish(&mut self) -> Result<Review> {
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
        let source = match stream.transfer {
            Transfer::Stage(source) => source,
            Transfer::Preview => Source::Drive,
        };
        let review = Review {
            source,
            current: self.target.current()?,
            file,
        };
        if matches!(stream.transfer, Transfer::Stage(_)) {
            self.stage = Stage::Staged(Receipt::from(&review));
        }
        Ok(review)
    }
    pub(super) fn check_approval(&mut self, review: &Review) -> Result<()> {
        match &self.stage {
            Stage::Staged(receipt) if *receipt == Receipt::from(review) => Ok(()),
            _ => {
                self.abort();
                Err("File changed".into())
            }
        }
    }

    /// Called only by the local review action after the operator approves.
    pub fn install(&mut self, review: &Review) -> Result<()> {
        self.check_approval(review)?;
        self.stage = Stage::Idle;
        let r = self.target.verify_and_select();
        if r.is_err() {
            self.abort();
        }
        r
    }
}
