//! One device-owned update, regardless of transport. Inspection uses the
//! fixed prefix only. The ESP-IDF verifier still authenticates the whole
//! staged application before the boot partition can change.
mod stream;
pub mod wire;
pub use stream::*;
#[cfg(target_os = "espidf")]
mod esp;
#[cfg(target_os = "espidf")]
mod sdk;
use crate::prelude::*;
#[cfg(target_os = "espidf")]
pub use esp::*;
use std::fmt::Write;

pub const PREFIX: usize = 448;
const APP_MAGIC: u32 = 0xabcd5432;
const RELEASE_OFFSET: usize = 288;
fn word(bytes: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(bytes[i..i + 2].try_into().unwrap())
}
fn number(bytes: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap())
}
fn plain(field: &[u8]) -> Result<String> {
    let invalid = "Invalid release record";
    let n = field.iter().position(|c| *c == 0).ok_or(invalid)?;
    if !field[..n].iter().all(|b| (32..=126).contains(b)) {
        return Err(invalid.into());
    }
    Ok(String::from_utf8(field[..n].to_vec()).unwrap())
}
fn version(text: &str) -> Result<[u16; 3]> {
    let mut parts = text.split('.');
    let mut out = [0; 3];
    for part in &mut out {
        let field = parts.next().ok_or("Invalid version")?;
        if !(1..=4).contains(&field.len()) || !field.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Invalid version".into());
        }
        *part = field.parse().map_err(|_| "Invalid version")?;
    }
    if parts.next().is_some() {
        return Err("Invalid version".into());
    }
    Ok(out)
}
fn hex(data: &[u8]) -> String {
    let mut s = String::with_capacity(data.len() * 2);
    for b in data {
        write!(s, "{b:02x}").unwrap();
    }
    s
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Lan,
    Usb,
    Drive,
}
impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Lan => "LAN admin",
            Self::Usb => "USB tool",
            Self::Drive => "USB drive",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Identity {
    pub board: String,
    pub profile: String,
    pub channel: String,
    pub built: String,
    pub summary: String,
    pub version: String,
    pub sdk: String,
    pub build: String,
    pub layout: u16,
    pub first: u16,
    pub last: u16,
    project: String,
    elf: [u8; 32],
}
impl Identity {
    pub fn decode(data: &[u8; PREFIX]) -> Result<Self> {
        let app = &data[32..RELEASE_OFFSET];
        let record = &data[RELEASE_OFFSET..];
        if number(app, 0) != APP_MAGIC {
            return Err("Incompatible app".into());
        }
        if &record[..4] != b"PCK1"
            || word(record, 4) != 1
            || word(record, 6) != 160
            || record[76] == 0
        {
            return Err("Invalid release record".into());
        }
        Ok(Self {
            layout: word(record, 8),
            first: word(record, 10),
            last: word(record, 12),
            board: plain(&record[16..48])?,
            profile: plain(&record[48..64])?,
            channel: plain(&record[64..76])?,
            built: plain(&record[76..100])?,
            summary: plain(&record[100..160])?,
            version: plain(&app[16..48])?,
            project: plain(&app[48..80])?,
            sdk: plain(&app[112..144])?,
            build: hex(&app[144..150]),
            elf: app[144..176].try_into().unwrap(),
        })
    }
    pub fn inspect(
        &self,
        bytes: &[u8; PREFIX],
        chip: u16,
        revision: u16,
    ) -> Result<(Identity, &'static str)> {
        if bytes[0] != 0xe9
            || word(bytes, 12) != chip
            || revision < word(bytes, 15)
            || word(bytes, 17) != 0 && revision > word(bytes, 17)
            || number(bytes, 28) < (PREFIX - 32) as u32
        {
            return Err("Incompatible app".into());
        }
        let next = Self::decode(bytes)?;
        if next.project != self.project
            || next.profile != self.profile
            || next.channel != self.channel
        {
            return Err("Wrong firmware profile".into());
        }
        if next.board != self.board {
            return Err("Wrong board".into());
        }
        if next.layout != self.layout || next.first > self.last || next.last < self.last {
            return Err("Incompatible layout".into());
        }
        if next.elf == self.elf {
            return Err("Already installed".into());
        }
        let kind = match version(&next.version)?.cmp(&version(&self.version)?) {
            std::cmp::Ordering::Less => "Downgrade",
            std::cmp::Ordering::Equal => "Rebuild",
            std::cmp::Ordering::Greater => "Update",
        };
        Ok((next, kind))
    }
    pub fn describe(&self) -> Json {
        json!({"version":self.version,"build":self.build,"built":self.built,"summary":self.summary,"sdk":self.sdk,
            "layout":self.layout,"firstSettings":self.first,"lastSettings":self.last})
    }
}
#[derive(Clone, Debug)]
pub struct Offer {
    pub image: Identity,
    pub length: usize,
    pub digest: [u8; 32],
    pub kind: &'static str,
}
#[derive(Clone, Debug)]
pub struct Review {
    pub source: Source,
    pub current: Identity,
    pub file: Offer,
}
impl Review {
    pub fn sha256(&self) -> String {
        hex(&self.file.digest)
    }
    pub fn describe(&self) -> Json {
        let r = &self.file.image;
        json!({"product":"Media puck","board":r.board,"profile":r.profile,"channel":r.channel,"source":self.source.name(),
            "kind":self.file.kind,"verification":"pending","bytes":self.file.length,"sha256":self.sha256(),
            "current":self.current.describe(),"proposed":r.describe()})
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boot {
    Checking,
    Confirm,
    Rollback,
}
pub fn check_boot(ms: u64, refreshed: bool, loaded: bool, input: bool) -> Boot {
    if ms >= 2500 && refreshed && loaded && input {
        Boot::Confirm
    } else if ms >= 8000 {
        Boot::Rollback
    } else {
        Boot::Checking
    }
}
