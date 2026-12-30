//! A real directory with FAT-like attributes and adjustable free space.
use puck_storage::drive::{Filesystem, Info};
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
};

pub(super) struct Directory {
    root: PathBuf,
    pub free: Cell<usize>,
    pub cluster: Cell<usize>,
}
impl Directory {
    pub fn new(name: &str) -> Self {
        let root =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self {
            root,
            free: Cell::new(2560),
            cluster: Cell::new(4096),
        }
    }
}
impl Filesystem for Directory {
    fn root(&self) -> &Path {
        &self.root
    }
    fn space(&self) -> Result<(usize, usize), String> {
        Ok((self.free.get(), self.cluster.get()))
    }
    fn info(&self, name: &str) -> Result<Option<Info>, String> {
        match fs::symlink_metadata(self.root().join(name)) {
            Ok(s) if !s.is_symlink() => Ok(Some(Info {
                dir: s.is_dir(),
                locked: s.permissions().readonly(),
                size: s.len() as usize,
            })),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            _ => Err("File unavailable".into()),
        }
    }

    fn lock(&self, name: &str, locked: bool) -> Result<(), String> {
        let path = self.root().join(name);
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
        Ok(())
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        // Remove only this test's new directory. Windows requires clearing
        // the read-only attribute on the factory examples before removal.
        let mut stack = vec![self.root.clone()];
        while let Some(path) = stack.pop() {
            for item in fs::read_dir(path).unwrap().flatten() {
                let ty = item.file_type().unwrap();
                if ty.is_dir() {
                    stack.push(item.path());
                }
                if ty.is_file() && item.metadata().unwrap().permissions().readonly() {
                    let path = item.path();
                    let relative = path.strip_prefix(self.root()).unwrap();
                    self.lock(relative.to_str().unwrap(), false).unwrap();
                }
            }
        }
        fs::remove_dir_all(&self.root).unwrap();
    }
}
