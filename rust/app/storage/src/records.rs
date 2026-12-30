//! The partition starts above the 24-bit cache window. Read a single
//! compressed slot on demand. Only storage activation reads a whole bank.
use crate::prelude::*;
use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use puck_config::handsets::{self, Profile};
use puck_policy::documents::assets::slots;
pub use puck_policy::documents::assets::{BANK, DRAWING, HEADER, MAP, ROLES};
use std::{fmt::Write as _, io::Write as _};

pub type Records = [Vec<u8>; ROLES.len()];

pub fn checksum(bytes: impl AsRef<[u8]>) -> Result<String> {
    #[cfg(target_os = "espidf")]
    let digest = media_transport::hash(bytes.as_ref()).ok_or("Digest unavailable")?;
    #[cfg(not(target_os = "espidf"))]
    let digest = {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes.as_ref())
    };
    let mut out = String::with_capacity(64);
    for byte in digest {
        write!(out, "{byte:02x}").unwrap();
    }
    Ok(out)
}
pub trait Flash: Send + Sync {
    fn size(&self) -> Result<usize>;
    fn read(&self, offset: usize, data: &mut [u8]) -> Result<()>;
    fn replace(&self, offset: usize, data: &[u8]) -> Result<()>;
}
fn word(data: &[u8], i: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(
        data.get(i..i + 4)
            .ok_or("Incomplete handset")?
            .try_into()
            .unwrap(),
    ) as usize)
}
fn append(out: &mut Vec<u8>, n: usize) {
    out.extend_from_slice(&(n as u32).to_le_bytes());
}
/// NVS stores a zero-based index. Only these two banks can be written.
/// None at a read site denotes the unbanked factory image at offset zero.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bank {
    First,
    Second,
}
impl Bank {
    pub(super) fn from_number(value: u64) -> Option<Self> {
        match value {
            0 => Some(Self::First),
            1 => Some(Self::Second),
            _ => None,
        }
    }
    pub fn number(self) -> u8 {
        match self {
            Self::First => 0,
            Self::Second => 1,
        }
    }
    fn offset(self) -> usize {
        usize::from(self.number()) * BANK
    }
}

fn extent(flash: &dyn Flash, bank: Bank) -> Result<(usize, usize)> {
    let size = flash.size()?;
    if size != 2 * BANK {
        return Err("Remote storage unavailable".into());
    }
    let base = bank.offset();
    let mut prefix = [0; 4];
    flash.read(base, &mut prefix)?;
    let length = word(&prefix, 0)?;
    if !(20..=BANK - 4).contains(&length) {
        return Err("Invalid remote bank size".into());
    }
    Ok((base + 4, length))
}
pub fn record(flash: &dyn Flash, role: &str, bank: Option<Bank>) -> Result<Vec<u8>> {
    let (base, size) = match bank {
        Some(bank) => extent(flash, bank)?,
        None => (0, flash.size()?),
    };
    if size < 20 {
        return Err("Remote storage unavailable".into());
    }
    let mut header = [0; 20];
    flash.read(base, &mut header)?;
    if !header.starts_with(b"RMT2") {
        return Err("No installed remote pack".into());
    }
    let mut offset = header.len();
    for (i, key) in ROLES.into_iter().enumerate() {
        let length = word(&header, 4 + i * 4)?;
        if length > size - offset {
            return Err("Incomplete handset".into());
        }
        if key == role && length != 0 {
            let mut payload = vec![0; length];
            flash.read(base + offset, &mut payload)?;
            return Ok(payload);
        }
        offset += length;
    }
    Err("No selected remote".into())
}
pub fn installed(flash: &dyn Flash, bank: Bank) -> Result<Vec<u8>> {
    let (base, length) = extent(flash, bank)?;
    let mut bytes = vec![0; length + 4];
    flash.read(base - 4, &mut bytes)?;
    if word(&bytes, 0)? != length || !bytes[4..].starts_with(b"RMT2") {
        return Err("Missing approved pack".into());
    }
    Ok(bytes)
}
pub fn write_verified(flash: &dyn Flash, bank: Bank, bytes: &[u8]) -> Result<()> {
    if flash.size()? != 2 * BANK || !(HEADER..=BANK).contains(&bytes.len()) {
        return Err("Remote storage unavailable".into());
    }
    // An unbanked factory image may straddle the bank boundary. A first
    // installation must not erase any part of an existing long record.
    if bank == Bank::Second {
        let mut header = [0; 20];
        flash.read(0, &mut header)?;
        if header.starts_with(b"RMT2") {
            let mut left = BANK - header.len();
            for i in 0..ROLES.len() {
                left = left
                    .checked_sub(word(&header, 4 + i * 4)?)
                    .ok_or("Factory pack overlaps bank")?;
            }
        }
    }
    let offset = bank.offset();
    flash.replace(offset, bytes)?;
    let mut saved = vec![0; bytes.len()];
    flash.read(offset, &mut saved)?;
    if saved != bytes {
        return Err("Remote verification failed".into());
    }
    Ok(())
}
pub(super) fn inflate(data: &[u8], length: usize) -> Result<Vec<u8>> {
    if !(5..=4 + MAP + DRAWING).contains(&length) {
        return Err("Invalid handset size".into());
    }
    let mut out = vec![0; length + 1];
    let mut z = Decompress::new(true);
    if !matches!(
        z.decompress(data, &mut out, FlushDecompress::Finish),
        Ok(Status::StreamEnd)
    ) || z.total_out() != length as u64
        || z.total_in() != data.len() as u64
    {
        return Err("Cannot decode handset".into());
    }
    out.truncate(length);
    Ok(out)
}
pub struct Pair {
    bytes: Vec<u8>,
    length: usize,
}
impl Pair {
    pub fn decode(packed: &[u8]) -> Result<Self> {
        let length = word(packed, 0)?;
        let bytes = inflate(&packed[4..], length)?;
        let length = word(&bytes, 0)?;
        if !(1..=MAP).contains(&length)
            || length >= bytes.len() - 4
            || bytes.len() - 4 - length > DRAWING
        {
            return Err("Invalid handset documents".into());
        }
        Ok(Self { bytes, length })
    }
    pub fn layout(&self) -> &[u8] {
        &self.bytes[4..4 + self.length]
    }
    pub fn svg(&self) -> &[u8] {
        &self.bytes[4 + self.length..]
    }
    pub fn read(&self, role: &str) -> Result<Profile> {
        let profile = handsets::installed(self.layout())?;
        if profile.device.role() != role {
            return Err("Wrong handset slot".into());
        }
        if checksum(self.svg())? != profile.image.sha256 {
            return Err("Drawing mismatch".into());
        }
        Ok(profile)
    }
}
pub fn compress(layout: &[u8], svg: &[u8]) -> Result<Vec<u8>> {
    if !(1..=MAP).contains(&layout.len()) || !(1..=DRAWING).contains(&svg.len()) {
        return Err("Invalid handset size".into());
    }
    let mut out = Vec::new();
    append(&mut out, 4 + layout.len() + svg.len());
    let mut z = ZlibEncoder::new(out, Compression::best());
    for bytes in [&(layout.len() as u32).to_le_bytes()[..], layout, svg] {
        z.write_all(bytes).map_err(|_| "Cannot pack handset")?;
    }
    z.finish().map_err(|_| "Cannot pack handset".into())
}
pub fn pack(records: &Records) -> Result<Vec<u8>> {
    let length = HEADER + records.iter().map(Vec::len).sum::<usize>();
    if length > BANK {
        return Err("Remote pack too large".into());
    }
    let mut out = Vec::with_capacity(length);
    append(&mut out, length - 4);
    out.extend_from_slice(b"RMT2");
    for data in records {
        append(&mut out, data.len());
    }
    for data in records {
        out.extend_from_slice(data);
    }
    Ok(out)
}
/// Reopen the proposed bytes before activation. Pair::decode checks both
/// document sizes. Pair::read validates the profile, role and drawing hash.
/// Only the selection and revision still need to be compared here.
pub fn review(bytes: &[u8], choices: &Json) -> Result<()> {
    let slots = slots(bytes)?;
    for (role, _) in choices.fields() {
        if !ROLES.contains(&role) {
            return Err(format!("Unknown handset role: {role}"));
        }
    }
    for (role, slot) in ROLES.into_iter().zip(slots) {
        match (choices.get(role), slot) {
            (None, []) => continue,
            (Some(_), []) | (None, _) => return Err(format!("Wrong bank slot for {role}")),
            (Some(choice), _) => {
                let profile = Pair::decode(slot)?.read(role)?;
                if choice["profile"].as_str() != Some(profile.id.as_str())
                    || choice["revision"].as_u64() != Some(u64::from(profile.revision))
                {
                    return Err(format!("Wrong handset or revision for {role}"));
                }
            }
        }
    }
    Ok(())
}
