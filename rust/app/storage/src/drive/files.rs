//! Operations common to the exported FAT drive and a host directory.
//! The backend holds the mount until every operation has finished.
use crate::prelude::*;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub struct Info {
    pub dir: bool,
    pub locked: bool,
    pub size: usize,
}

pub trait Filesystem {
    fn root(&self) -> &Path;
    fn info(&self, name: &str) -> Result<Option<Info>>;
    /// Free clusters and bytes in each cluster.
    fn space(&self) -> Result<(usize, usize)>;
    fn lock(&self, name: &str, locked: bool) -> Result<()>;
    fn published(&self, _name: &str, _body: &str, _locked: bool) {}
}

pub struct Drive<F> {
    pub filesystem: F,
}

impl<F: Filesystem> Drive<F> {
    pub fn new(filesystem: F) -> Self {
        Self { filesystem }
    }
    pub fn root(&self) -> &Path {
        self.filesystem.root()
    }
    pub fn path(&self, name: &str) -> PathBuf {
        self.root().join(name)
    }
    pub fn directory(&self, name: &str) -> Result<()> {
        match self.filesystem.info(name)? {
            Some(v) if v.dir => Ok(()),
            Some(_) => Err("Conflicting file".into()),
            None => fs::create_dir(self.path(name)).map_err(|_| "Cannot create directory".into()),
        }
    }
    pub fn read(&self, name: &str, limit: usize) -> Result<String> {
        let mut data = String::new();
        fs::File::open(self.path(name))
            .and_then(|f| f.take(limit as u64 + 1).read_to_string(&mut data))
            .map_err(|_| "Cannot read file")?;
        if data.len() > limit {
            return Err("File too large".into());
        }
        Ok(data)
    }
    pub fn writable(&self, name: &str) -> Result<()> {
        if let Some(s) = self.filesystem.info(name)? {
            if s.dir {
                return Err("Conflicting directory".into());
            }
            if s.locked {
                self.filesystem.lock(name, false)?;
            }
        }
        Ok(())
    }
    pub fn refresh(&self, name: &str, text: &str, locked: bool) -> Result<()> {
        let info = self.filesystem.info(name)?;
        if info.as_ref().is_some_and(|s| s.dir) {
            return Err("Conflicting directory".into());
        }
        let same = info.as_ref().is_some_and(|s| s.size == text.len())
            && self.read(name, text.len()).is_ok_and(|v| v == text);
        let old = info.is_some_and(|s| s.locked);
        if same && old == locked {
            return Ok(());
        }
        if old {
            self.filesystem.lock(name, false)?;
        }
        if !same {
            fs::File::create(self.path(name))
                .and_then(|mut f| {
                    f.write_all(text.as_bytes())?;
                    f.flush()
                })
                .map_err(|_| "Cannot write file")?;
        }
        if locked {
            self.filesystem.lock(name, true)?;
        }
        if self.read(name, text.len())? != text
            || !self
                .filesystem
                .info(name)?
                .is_some_and(|s| s.locked == locked)
        {
            return Err("File verification failed".into());
        }
        Ok(())
    }
}
