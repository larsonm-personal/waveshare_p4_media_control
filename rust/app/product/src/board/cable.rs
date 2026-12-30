//! ESP-EMU transports complete IP packets. Each UART fragment is
//! acknowledged before the host can send another into the small FIFO.
use super::{Station, sdk::*};
use crate::{platform::task, prelude::*, private::Secret};
use std::{
    net::Ipv4Addr,
    ptr,
    sync::{
        Mutex,
        atomic::{AtomicI32, Ordering},
    },
};
const MTU: usize = 1500;
pub const CAPACITY: usize = 2 * 1024 * 1024;
const OFFSET: u32 = 32 * 1024 * 1024 - CAPACITY as u32;
static STATUS: AtomicI32 = AtomicI32::new(0);

pub fn boot_window() -> Result<Secret<Vec<u8>>> {
    fn read(offset: u32, buf: &mut [u8]) -> Result<()> {
        if unsafe { esp_flash_read(ptr::null_mut(), buf.as_mut_ptr(), offset, buf.len() as u32) }
            != 0
        {
            return Err("Cannot read virtual disk".into());
        }
        Ok(())
    }
    let mut n = [0; 4];
    read(OFFSET, &mut n)?;
    let size = u32::from_le_bytes(n) as usize;
    if size > CAPACITY - 4 {
        return Err("Virtual disk too large".into());
    }
    let mut bytes = Secret::new(vec![0; size]);
    read(OFFSET + 4, &mut bytes)?;
    Ok(bytes)
}
pub fn take<'a>(bytes: &mut &'a [u8]) -> Result<&'a [u8]> {
    let len = bytes.split_off(..4).ok_or("Short virtual disk")?;
    bytes
        .split_off(..u32::from_le_bytes(len.try_into().unwrap()) as usize)
        .ok_or("Short virtual file".into())
}
pub fn start(wifi: &Json, noise: &[u8]) -> Result<Station> {
    if !unsafe { media_emu_seed(noise.as_ptr(), noise.len()) } {
        return Err("No virtual entropy".into());
    }
    let Some(prefix @ 8..=30) = wifi["prefix"].as_u64() else {
        return Err("Bad virtual network prefix".into());
    };
    let ip = |key: &str| {
        wifi[key]
            .text()
            .parse::<Ipv4Addr>()
            .map(|a| a.octets())
            .map_err(|_| "Bad virtual address")
    };
    let sta = Station {
        address: ip("ip")?,
        mask: (u32::MAX << (32 - prefix)).to_be_bytes(),
        ssid: wifi["ssid"].string(),
        interface: "wifi".into(),
    };
    let gateway = ip("gateway")?;
    if !unsafe {
        media_emu_start(
            sta.address.as_ptr(),
            sta.mask.as_ptr(),
            gateway.as_ptr(),
            wifi["epoch"].as_u64().unwrap_or_default(),
        )
    } {
        return Err("Cannot initialize virtual link".into());
    }
    task::start("net-in", 6144, 4, receive)?;
    unsafe {
        printf(c"IP ready\n".as_ptr());
    }
    Ok(sta)
}
pub(super) fn transmit(packet: &[u8]) -> bool {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    if packet.len() > MTU {
        return false;
    }
    crate::device::timing::packet(packet, crate::admin::web::PORT);
    static LINE: Mutex<[u8; 2 * MTU + 1]> = Mutex::new([0; 2 * MTU + 1]);
    let mut line = LINE.lock().unwrap();
    for (i, &b) in packet.iter().enumerate() {
        line[i * 2] = HEX[usize::from(b >> 4)];
        line[i * 2 + 1] = HEX[usize::from(b & 15)];
    }
    line[packet.len() * 2] = 0;
    // Print in one call so no diagnostics interleave with the packet.
    unsafe {
        printf(c"IP %s\n".as_ptr(), line.as_ptr());
    }
    true
}
fn receive() {
    let mut packet = Vec::<u8>::with_capacity(MTU);
    let mut fragment = [0; 128];
    let mut prefix = None;
    let mut high = None;
    loop {
        let n = unsafe { media_emu_uart(fragment.as_mut_ptr(), fragment.len()) };
        assert!(n > 0);
        for &c in &fragment[..n as usize] {
            match c {
                b'\r' => {}
                b'\n' => {
                    match prefix {
                        Some(b'!') => STATUS.store(1, Ordering::Release),
                        Some(b'?') => STATUS.store(-1, Ordering::Release),
                        Some(b'=') if !packet.is_empty() && high.is_none() => unsafe {
                            media_emu_receive(packet.as_mut_ptr(), packet.len())
                        },
                        _ => {}
                    }
                    if prefix != Some(b'+') {
                        packet.clear();
                    }
                    prefix = None;
                    high = None;
                    unsafe {
                        printf(c"IP ready\n".as_ptr());
                    }
                }
                _ if prefix.is_none() => prefix = Some(c),
                _ => {
                    let digit = (c as char).to_digit(16).expect("Invalid virtual packet") as u8;
                    assert!(packet.len() < MTU);
                    if let Some(a) = high.take() {
                        packet.push((a << 4) | digit);
                    } else {
                        high = Some(digit);
                    }
                }
            }
        }
    }
}
pub fn transfer(bytes: &[u8]) -> bool {
    STATUS.store(0, Ordering::Release);
    unsafe {
        printf(c"MEDIA %p %u\n".as_ptr(), bytes.as_ptr(), bytes.len());
    }
    for _ in 0..200 {
        let value = STATUS.load(Ordering::Acquire);
        if value != 0 {
            return value > 0;
        }
        task::pause(1);
    }
    false
}
