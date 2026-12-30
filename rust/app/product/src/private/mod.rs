//! Files that receive secrets are replaced with a blank form immediately.
//! Device secrets and public settings use separate storage.
pub mod account;
#[cfg(test)]
mod tests;
pub mod wifi;
use crate::prelude::*;
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};
pub use zeroize::Zeroizing as Secret;
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Copy)]
pub enum Kind {
    Blob,
    Text,
    Byte,
    Number,
}
#[derive(Clone, Copy)]
pub struct Record {
    pub namespace: &'static str,
    pub name: &'static str,
    pub limit: usize,
    pub kind: Kind,
}
impl Record {
    pub const fn blob(namespace: &'static str, name: &'static str, limit: usize) -> Self {
        Self {
            namespace,
            name,
            limit,
            kind: Kind::Blob,
        }
    }
    pub const fn byte(namespace: &'static str, name: &'static str) -> Self {
        Self {
            namespace,
            name,
            limit: 1,
            kind: Kind::Byte,
        }
    }
}

/// One approved record at a time. Missing data and damaged storage must
/// remain distinguishable even when reading during startup.
pub trait Store {
    fn read(&self, key: Record) -> Result<Option<Vec<u8>>>;
    fn replace(&self, key: Record, value: Option<&[u8]>) -> Result<()>;
    fn seal(&self, space: &str, context: &str, secret: &str) -> Result<String>;
    fn open(
        &self,
        space: &str,
        context: &str,
        record: &str,
        limit: usize,
    ) -> Result<Secret<String>>;
}

pub fn take_field(data: &mut Json, name: &str) -> Option<Secret<String>> {
    if let Json::String(s) = data.get_mut(name)?.take() {
        Some(Zeroizing::new(s))
    } else {
        None
    }
}

pub fn reset_entry(
    file: &Path,
    form: &str,
    limit: usize,
    inspect: bool,
) -> Result<Secret<Vec<u8>>> {
    let mut buf = Zeroizing::new(Vec::new());
    let mut error = None;
    match File::open(file) {
        Ok(input) => {
            input
                .take((limit + 1) as u64)
                .read_to_end(&mut buf)
                .map_err(|_| "Cannot read entry file")?;
            if buf.as_slice() == form.as_bytes() {
                buf.zeroize();
                return Ok(buf);
            }
            if inspect {
                if buf.len() > limit {
                    error = Some(if limit == 1024 {
                        "Settings over 1 KiB"
                    } else {
                        "Entry file too large"
                    });
                }
                if buf.is_empty() {
                    error = Some("Empty entry file");
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("Cannot open entry file".into()),
    }
    File::create(file)
        .and_then(|mut out| {
            out.write_all(form.as_bytes())?;
            out.flush()
        })
        .map_err(|_| "Cannot restore template")?;
    if !inspect {
        buf.zeroize();
    }
    if let Some(error) = error {
        return Err(error.into());
    }
    Ok(buf)
}
pub mod devices;
