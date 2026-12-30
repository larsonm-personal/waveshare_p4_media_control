#[cfg(target_os = "espidf")]
use super::sdk::*;
use crate::prelude::*;
#[cfg(target_os = "espidf")]
use std::ffi::CString;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub struct Volume {
    root: PathBuf,
    #[cfg(target_os = "espidf")]
    drive: i32,
}
pub(crate) struct Info {
    pub dir: bool,
    pub locked: bool,
    pub size: usize,
}
impl Volume {
    #[cfg(not(target_os = "espidf"))]
    pub fn open(root: &Path) -> Self {
        Self { root: root.into() }
    }
    #[cfg(target_os = "espidf")]
    pub fn mount(provision: bool) -> Result<Self> {
        use crate::{device::records::Flash, platform::flash::Partition};
        let part = Partition::named(c"update");
        let (raw, size, _) = part.locate().map_err(|_| "Drive unavailable")?;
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
        let drive = unsafe { media_fat_mount(erased) };
        if drive < 0 {
            return Err("Drive unavailable".into());
        }
        Ok(Self {
            drive,
            root: "/drive".into(),
        })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
    #[cfg(target_os = "espidf")]
    pub(crate) fn fat_path(&self, name: &str) -> Result<CString> {
        let index = unsafe { ff_diskio_get_pdrv_wl(self.drive) };
        if index == 255 {
            return Err("Drive unavailable".into());
        }
        CString::new(format!("{index}:/{name}")).map_err(|_| "Invalid path".into())
    }
    #[cfg(target_os = "espidf")]
    pub(crate) fn info(&self, name: &str) -> Result<Option<Info>> {
        let mut size = 0;
        let path = self.fat_path(name)?;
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
    #[cfg(not(target_os = "espidf"))]
    pub(crate) fn info(&self, name: &str) -> Result<Option<Info>> {
        match fs::symlink_metadata(self.path(name)) {
            Ok(s) if !s.is_symlink() => Ok(Some(Info {
                dir: s.is_dir(),
                locked: s.permissions().readonly(),
                size: s.len() as usize,
            })),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            _ => Err("File unavailable".into()),
        }
    }
    #[cfg(target_os = "espidf")]
    pub(super) fn space(&self) -> Result<(usize, usize)> {
        let mut cluster = 0;
        let path = self.fat_path("")?;
        let free = unsafe { media_fat_free(path.as_ptr(), &mut cluster) };
        if cluster == 0 {
            return Err("No drive capacity".into());
        }
        Ok((free, cluster))
    }
    #[cfg(not(target_os = "espidf"))]
    pub(super) fn space(&self) -> Result<(usize, usize)> {
        Ok((2560, 4096))
    }
    pub(crate) fn lock(&self, name: &str, locked: bool) -> Result<()> {
        #[cfg(target_os = "espidf")]
        {
            let path = self.fat_path(name)?;
            if !unsafe { media_fat_lock(path.as_ptr(), locked) } {
                return Err("Cannot update file attributes".into());
            }
        }
        #[cfg(not(target_os = "espidf"))]
        {
            let path = self.path(name);
            let mut p = fs::metadata(&path)
                .map_err(|_| "File unavailable")?
                .permissions();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                p.set_mode(if locked {
                    p.mode() & !0o222
                } else {
                    p.mode() | 0o200
                });
            }
            #[cfg(not(unix))]
            p.set_readonly(locked);
            fs::set_permissions(path, p).map_err(|_| "Cannot update file attributes")?;
        }
        Ok(())
    }
    pub fn directory(&self, name: &str) -> Result<()> {
        match self.info(name)? {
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
        if let Some(s) = self.info(name)? {
            if s.dir {
                return Err("Conflicting directory".into());
            }
            if s.locked {
                self.lock(name, false)?;
            }
        }
        Ok(())
    }
    pub fn refresh(&self, name: &str, text: &str, locked: bool) -> Result<()> {
        let info = self.info(name)?;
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
            self.lock(name, false)?;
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
            self.lock(name, true)?;
        }
        if self.read(name, text.len())? != text
            || !self.info(name)?.is_some_and(|s| s.locked == locked)
        {
            return Err("File verification failed".into());
        }
        Ok(())
    }
}
#[cfg(target_os = "espidf")]
impl Drop for Volume {
    fn drop(&mut self) {
        unsafe {
            media_fat_unmount(self.drive);
        }
    }
}
