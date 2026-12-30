//! A DNS-SD announcement on an isolated lwIP interface. The query
//! takes the same IDF mDNS path as the standalone board.
use super::*;
use crate::platform::discovery;
use puck_policy::network::Station;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

static PEERS: AtomicU32 = AtomicU32::new(0);
const SERVICE: &[u8] = b"\x0f_home-assistant\x04_tcp\x05local\0";
fn station() -> Station {
    Station {
        interface: "st1".into(),
        ssid: "Puck test network".into(),
        address: [192, 0, 2, 161],
        mask: [255, 255, 255, 224],
    }
}
pub fn prepare(mode: &str) -> Result<()> {
    PEERS.store(
        match mode {
            "none" => 0,
            "two" => 2,
            _ => 1,
        },
        Relaxed,
    );
    let s = station();
    // SAFETY: the adapter copies the four bytes of each IPv4 array during startup.
    if !unsafe { sdk::media_virtual_station(s.address.as_ptr(), s.mask.as_ptr()) } {
        return Err("mDNS interface unavailable".into());
    }
    Ok(())
}
pub fn search() -> Json {
    let Some(rows) = discovery::query(c"_home-assistant") else {
        return json!({"servers":[],"failed":true});
    };
    let mut found = BTreeMap::new();
    for row in rows {
        if !station().local(&row.host) {
            continue;
        }
        let name = if row.location.is_empty() {
            row.instance
        } else {
            row.location
        };
        let tls = row.url.starts_with("https://") || row.url.is_empty() && row.port == 443;
        let scheme = if tls { "https" } else { "http" };
        let origin = format!("{scheme}://{}:{}", row.host, row.port);
        found.entry(origin).or_insert(name);
    }
    let servers = found
        .into_iter()
        .map(|(origin, name)| json!({"origin":origin,"name":name}))
        .collect::<Vec<_>>();
    json!({"servers":servers,"failed":false})
}
pub fn question(data: &[u8]) -> bool {
    let q = 14 + 20 + 8 + 12;
    if data.len() < q + SERVICE.len() + 4
        || data[23] != 17
        || !data[q..].starts_with(SERVICE)
        || data[q + SERVICE.len() + 1] != 12
    {
        return false;
    }
    println!("OTA mDNS query");
    PEERS.load(Relaxed) != 0
}
pub fn answer() {
    let count = PEERS.load(Relaxed);
    if count != 0 {
        announce(
            163,
            "Cinema",
            8444,
            "internal_url=https://cinema.local:8444",
        );
        if count == 2 {
            announce(
                164,
                "Workshop",
                8123,
                "internal_url=http://workshop.local:8123",
            );
        }
        println!("OTA mDNS reply");
    }
}
fn word(buf: &mut Vec<u8>, value: usize) {
    buf.extend_from_slice(&(value as u16).to_be_bytes());
}
fn label(buf: &mut Vec<u8>, s: &str) {
    buf.push(s.len() as u8);
    buf.extend_from_slice(s.as_bytes());
}
fn record(buf: &mut Vec<u8>, kind: usize, size: usize) {
    for n in [kind, 1, 0, 120, size] {
        word(buf, n);
    }
}
fn announce(host: u8, name: &str, port: usize, url: &str) {
    let mut dns = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 4];
    dns.extend_from_slice(SERVICE);
    record(&mut dns, 12, name.len() + 3);
    let instance = 0xc000 | dns.len();
    label(&mut dns, name);
    word(&mut dns, 0xc00c);
    word(&mut dns, instance);
    record(&mut dns, 33, 6 + name.len() + 8);
    for field in [0, 0, port] {
        word(&mut dns, field);
    }
    let target = 0xc000 | dns.len();
    label(&mut dns, name);
    label(&mut dns, "local");
    dns.push(0);
    const EXTERNAL: &str = "base_url=https://public.example:443";
    word(&mut dns, instance);
    record(&mut dns, 16, EXTERNAL.len() + url.len() + 2);
    label(&mut dns, EXTERNAL);
    label(&mut dns, url);
    // The second adapter is deliberately outside this station's /27.
    for ip in [host, 7] {
        word(&mut dns, target);
        record(&mut dns, 1, 4);
        dns.extend_from_slice(&[192, 0, 2, ip]);
    }
    let mut frame = vec![1, 0, 0x5e, 0, 0, 0xfb, 2, 0, 0, 0, 0, host, 8, 0, 0x45, 0];
    word(&mut frame, 28 + dns.len());
    frame.extend_from_slice(&[0, 0, 0, 0, 255, 17, 0, 0, 192, 0, 2, host, 224, 0, 0, 251]);
    let mut checksum = 0u32;
    let (header, tail) = frame[14..].as_chunks::<2>();
    debug_assert!(tail.is_empty());
    for &pair in header {
        checksum += u32::from(u16::from_be_bytes(pair));
    }
    while checksum > 0xffff {
        checksum = (checksum & 0xffff) + (checksum >> 16);
    }
    frame[24..26].copy_from_slice(&(!(checksum as u16)).to_be_bytes());
    for value in [5353, 5353, 8 + dns.len(), 0] {
        word(&mut frame, value);
    }
    frame.extend_from_slice(&dns);
    // SAFETY: the network adapter copies the complete frame before handing
    // its own buffer to ESP-NETIF.
    unsafe { sdk::media_virtual_receive(frame.as_ptr(), frame.len()) };
}
