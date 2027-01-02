//! The emulator's boot block and virtual USB writes use the same
//! length-prefixed fields. The network cable has its own framing.
mod cable;
#[cfg(all(target_os = "espidf", feature = "emulator"))]
pub use cable::{Event, MTU, Receiver, encode};

use crate::prelude::*;
use puck_policy::network::Station;
use puck_profiles::Secret;
use std::net::Ipv4Addr;

pub const CAPACITY: usize = 2 * 1024 * 1024;
type Files = BTreeMap<String, Vec<u8>>;

#[derive(Deserialize)]
struct Lease {
    ip: Ipv4Addr,
    gateway: Ipv4Addr,
    prefix: u8,
    ssid: String,
    bars: Option<i32>,
    #[serde(default)]
    epoch: u64,
    #[serde(default)]
    virtual_room: bool,
}

pub struct Boot<'a> {
    pub station: Station,
    pub gateway: [u8; 4],
    pub bars: Option<u8>,
    pub epoch: u64,
    pub seed: &'a [u8; 48],
    pub random: Secret<[u8; 20]>,
    pub files: Files,
}

fn take<'a>(rest: &mut &'a [u8]) -> Result<&'a [u8]> {
    let (word, body) = rest.split_first_chunk::<4>().ok_or("Short virtual disk")?;
    let (field, tail) = body
        .split_at_checked(u32::from_le_bytes(*word) as usize)
        .ok_or("Short virtual file")?;
    *rest = tail;
    Ok(field)
}

impl<'a> Boot<'a> {
    pub fn parse(mut rest: &'a [u8]) -> Result<Self> {
        if rest.len() > CAPACITY - 4 {
            return Err("Virtual disk too large".into());
        }
        let lease: Lease =
            serde_json::from_slice(take(&mut rest)?).map_err(|_| "Invalid virtual lease")?;
        if !(8..=30).contains(&lease.prefix) {
            return Err("Bad virtual network prefix".into());
        }
        let seed = take(&mut rest)?
            .try_into()
            .map_err(|_| "Invalid virtual seed")?;
        let random = Secret::new(
            take(&mut rest)?
                .try_into()
                .map_err(|_| "Invalid virtual random bytes")?,
        );
        let mut files = Files::new();
        while !rest.is_empty() {
            let name =
                std::str::from_utf8(take(&mut rest)?).map_err(|_| "Invalid virtual filename")?;
            let data = take(&mut rest)?;
            files.entry(name.into()).or_insert_with(|| data.to_vec());
        }
        // Only the dedicated local cable can select the loopback Webmin origin.
        // Never infer the mode from an SSID or a browser-supplied header.
        if lease.virtual_room
            && (lease.ip.octets() != [192, 0, 2, 2]
                || lease.gateway.octets() != [192, 0, 2, 1]
                || lease.prefix != 24)
        {
            return Err("Invalid isolated room lease".into());
        }
        let station = Station {
            address: lease.ip.octets(),
            mask: (u32::MAX << (32 - lease.prefix)).to_be_bytes(),
            ssid: lease.ssid,
            interface: if lease.virtual_room {
                "virtual-room"
            } else {
                "wifi"
            }
            .into(),
        };
        Ok(Self {
            station,
            gateway: lease.gateway.octets(),
            bars: lease.bars.and_then(|n| u8::try_from(n.min(4)).ok()),
            epoch: lease.epoch,
            seed,
            random,
            files,
        })
    }
}

/// Reserve once. A rejected export still needs a receipt in NVS, so
/// return None before allocating or posting an oversized transfer.
pub fn export(files: &Files) -> Option<Vec<u8>> {
    let mut total = 0;
    for (name, data) in files {
        let size = name.len().checked_add(data.len())?.checked_add(8)?;
        if size > CAPACITY - total {
            return None;
        }
        total += size;
    }
    let mut bytes = Vec::with_capacity(total);
    for (name, data) in files {
        for field in [name.as_bytes(), data.as_slice()] {
            bytes.extend_from_slice(&(field.len() as u32).to_le_bytes());
            bytes.extend_from_slice(field);
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(fields: &[&[u8]]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for field in fields {
            bytes.extend_from_slice(&(field.len() as u32).to_le_bytes());
            bytes.extend_from_slice(field);
        }
        bytes
    }
    const STATION:&[u8]=br#"{"ip":"192.0.2.2","gateway":"192.0.2.1","prefix":24,"ssid":"Lab","bars":null,"epoch":123}"#;

    #[test]
    fn virtual_room_requires_the_isolated_lease() {
        let parse = |lease: &[u8]| {
            let block = disk(&[lease, &[1; 48], &[2; 20]]);
            Boot::parse(&block).map(|boot| boot.station.interface)
        };
        assert_eq!(parse(STATION).unwrap(), "wifi");
        let lease = br#"{"ip":"192.0.2.2","gateway":"192.0.2.1","prefix":24,"ssid":"Lab","virtual_room":true}"#;
        assert_eq!(parse(lease).unwrap(), "virtual-room");
        let other = br#"{"ip":"192.168.1.2","gateway":"192.168.1.1","prefix":24,"ssid":"Lab","virtual_room":true}"#;
        assert!(parse(other).is_err());
    }

    #[test]
    fn virtual_files_use_the_same_format_in_both_directions() {
        let header = disk(&[STATION, &[1; 48], &[2; 20]]);
        let files = disk(&[b"a", b"body", b"b", b""]);
        let mut full = header.clone();
        full.extend_from_slice(&files);
        let media = Boot::parse(&full).unwrap();
        assert_eq!(media.station.host(), "192.0.2.2");
        assert_eq!(media.station.mask, [255, 255, 255, 0]);
        assert_eq!(media.gateway, [192, 0, 2, 1]);
        assert_eq!(media.bars, None);
        assert_eq!(media.epoch, 123);
        assert_eq!(*media.seed, [1; 48]);
        assert_eq!(*media.random, [2; 20]);
        assert_eq!(export(&media.files), Some(files));
        for end in 0..header.len() {
            assert!(Boot::parse(&header[..end]).is_err());
        }
        assert!(Boot::parse(&full[..full.len() - 1]).is_err());
        assert!(Boot::parse(&disk(&[STATION, &[1; 47], &[2; 20]])).is_err());
        assert!(Boot::parse(&disk(&[STATION, &[1; 48], &[2; 19]])).is_err());
        assert!(Boot::parse(&u32::MAX.to_le_bytes()).is_err());
    }

    #[test]
    fn transfer_rejects_one_byte_past_the_virtual_disk_boundary() {
        let mut files = Files::from([("x".into(), vec![0; CAPACITY - 9])]);
        assert_eq!(export(&files).unwrap().len(), CAPACITY);
        files.get_mut("x").unwrap().push(1);
        assert!(export(&files).is_none());
    }
}
