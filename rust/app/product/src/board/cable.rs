//! ESP-EMU transports complete IP packets. Each UART fragment is
//! acknowledged before the host can send another into the small FIFO.
use super::sdk::*;
use crate::device::emulator::{self, Boot, CAPACITY, Event, MTU, Receiver};
use crate::platform::task;
use crate::prelude::*;
use puck_profiles::Secret;
use std::{
    ptr,
    sync::{
        Mutex,
        atomic::{AtomicI32, Ordering},
    },
};
const OFFSET: u32 = 32 * 1024 * 1024 - CAPACITY as u32;
static STATUS: AtomicI32 = AtomicI32::new(0);

pub fn boot_window() -> Result<Secret<Vec<u8>>> {
    fn read(offset: u32, buf: &mut [u8]) -> Result<()> {
        // SAFETY: IDF fills exactly the bounded boot window in this call.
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
pub fn start(boot: &Boot<'_>) -> Result<()> {
    use crate::platform::sdk::{EventConfig, esp_vfs_eventfd_register};
    // SAFETY: one registration during emulator startup. IDF copies max_fds.
    if unsafe { esp_vfs_eventfd_register(&EventConfig { max_fds: 2 }) } != 0 {
        return Err("Cannot initialize receiver events".into());
    }
    // SAFETY: IDF initializes its local state from these fixed size arrays
    // before returning. The flash window may be erased afterwards.
    if !unsafe { media_emu_seed(boot.seed.as_ptr(), boot.seed.len()) } {
        return Err("No virtual entropy".into());
    }
    // SAFETY: the adapter copies exactly four bytes from each IPv4 array.
    if !unsafe {
        media_emu_start(
            boot.station.address.as_ptr(),
            boot.station.mask.as_ptr(),
            boot.gateway.as_ptr(),
            boot.epoch,
        )
    } {
        return Err("Cannot initialize virtual link".into());
    }
    task::start("net-in", 6144, 4, receive)?;
    ready();
    Ok(())
}

fn ready() {
    // SAFETY: a static, terminated format without substitutions.
    unsafe {
        printf(c"IP ready\n".as_ptr());
    }
}

pub(super) fn transmit(packet: &[u8]) -> bool {
    static LINE: Mutex<[u8; 2 * MTU + 1]> = Mutex::new([0; 2 * MTU + 1]);
    let mut line = LINE.lock().unwrap();
    if !emulator::encode(packet, &mut line) {
        return false;
    }
    crate::device::timing::packet(packet, crate::admin::web::PORT);
    // Print in one call so no diagnostics interleave with the packet.
    // SAFETY: encode terminated the line and the mutex guards it through printf.
    unsafe {
        printf(
            c"IP %s\n".as_ptr(),
            line.as_ptr().cast::<std::ffi::c_char>(),
        );
    }
    true
}
fn receive() {
    let mut reader = Receiver::new();
    let mut fragment = [0; 128];
    loop {
        // SAFETY: the virtual console writes into the given slice only.
        let n = unsafe { media_emu_uart(fragment.as_mut_ptr(), fragment.len()) };
        if n <= 0 || n as usize > fragment.len() {
            task::pause(1);
            continue;
        }
        reader.read(&fragment[..n as usize], |event| match event {
            Event::Ready => ready(),
            Event::Receipt(ok) => STATUS.store(if ok { 1 } else { -1 }, Ordering::Release),
            #[cfg(feature = "hid-trial")]
            Event::Packet(packet) if super::hid_trial::accept(packet) => {}
            #[cfg(feature = "network-trial")]
            Event::Packet(packet) if super::recovery::accept(packet) => {}
            Event::Packet(packet) => {
                // SAFETY: the C adapter copies the complete datagram into
                // an lwIP pbuf before handing it to the network stack.
                unsafe { media_emu_receive(packet.as_mut_ptr(), packet.len()) }
            }
        });
    }
}
pub fn transfer(bytes: &[u8]) -> bool {
    STATUS.store(0, Ordering::Release);
    // SAFETY: %p only prints the address. The slice stays borrowed while
    // the emulator reads it and acknowledges this transfer.
    unsafe {
        printf(
            c"MEDIA %p %u\n".as_ptr(),
            bytes.as_ptr().cast::<std::ffi::c_void>(),
            bytes.len() as u32,
        );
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
