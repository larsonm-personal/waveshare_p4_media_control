//! One TinyUSB session. Callbacks publish only connection and media
//! ownership. The worker drains the bounded vendor FIFO and owns the OTA
//! writer. The driver is always torn down before remounting the volume.
use super::sdk::*;
use crate::{
    device::update::{
        Review, Source, Target, Writer,
        wire::{Upload, finish_reply},
    },
    prelude::*,
};
use std::{
    ffi::CString,
    ptr,
    sync::atomic::{
        AtomicBool, AtomicU8,
        Ordering::{AcqRel, Acquire, Release},
    },
    thread,
    time::Duration,
};

static DETACHED: AtomicBool = AtomicBool::new(false);
static MEDIUM: AtomicU8 = AtomicU8::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
pub(super) fn event(kind: u32) {
    match kind {
        0 => DETACHED.store(true, Release),
        1 => MEDIUM.store(1, Release),
        2 => {
            let _ = MEDIUM.compare_exchange(1, 2, AcqRel, Acquire);
        }
        _ => MEDIUM.store(3, Release),
    }
}
fn ids(source: Source) -> Option<(u16, u16)> {
    let mut ids = [0; 3];
    unsafe {
        media_usb_ids(ids.as_mut_ptr());
    }
    let [vendor, tool, drive] = ids;
    let product = match source {
        Source::Drive => drive,
        Source::Usb => tool,
        Source::Lan => return None,
    };
    (vendor != 0 && product != 0 && tool != drive).then_some((vendor, product))
}
pub fn enabled(source: Source) -> bool {
    ids(source).is_some()
}
pub fn connected() -> bool {
    !DETACHED.load(Acquire)
}
pub struct Link {
    drive: i32,
    medium: Handle,
    started: bool,
    serial: CString,
}
// SAFETY: the lease is exclusive. The TinyUSB task uses the immutable
// serial bytes and atomics only. No driver-SDK pointer is dereferenced by Rust.
unsafe impl Send for Link {}
impl Drop for Link {
    fn drop(&mut self) {
        unsafe {
            if self.started {
                tinyusb_driver_uninstall();
            }
            if !self.medium.is_null() {
                tinyusb_msc_delete_storage(self.medium);
                tinyusb_msc_uninstall_driver();
            }
            if self.drive >= 0 {
                wl_unmount(self.drive);
            }
        }
        BUSY.store(false, Release);
    }
}
fn wait(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}
impl Link {
    pub fn attach(source: Source) -> Result<Self> {
        let (vendor, product) = ids(source).ok_or("USB unavailable")?;
        let mut mac = [0; 6];
        if unsafe { esp_efuse_mac_get_default(mac.as_mut_ptr()) } != 0 {
            return Err("USB unavailable".into());
        }
        let serial =
            CString::new(mac.iter().map(|b| format!("{b:02x}")).collect::<String>()).unwrap();
        if BUSY.swap(true, AcqRel) {
            return Err("USB busy".into());
        }
        let mut link = Self {
            drive: -1,
            medium: ptr::null_mut(),
            started: false,
            serial,
        };
        DETACHED.store(false, Release);
        MEDIUM.store(0, Release);
        let msc = source == Source::Drive;
        if msc {
            link.drive = unsafe { media_usb_mount() };
            if link.drive < 0 || !unsafe { media_usb_storage(link.drive, &mut link.medium) } {
                return Err("Drive unavailable".into());
            }
        }
        // SAFETY: the heap allocation inside serial remains stable until
        // the driver is uninstalled. A failed start drops partial state.
        link.started = unsafe { media_usb_start(msc, vendor, product, link.serial.as_ptr()) };
        if !link.started {
            return Err("USB unavailable".into());
        }
        Ok(link)
    }
    pub fn wait_for_eject(self, cancel: impl Fn() -> bool) -> Result<()> {
        while !cancel() && connected() {
            match MEDIUM.load(Acquire) {
                2 => {
                    wait(80);
                    if !cancel()
                        && connected()
                        && MEDIUM.load(Acquire) == 2
                        && unsafe { media_usb_returned(self.medium) }
                    {
                        return Ok(());
                    }
                    break;
                }
                3 => break,
                _ => wait(25),
            }
        }
        Err(if cancel() {
            "Transfer cancelled"
        } else if connected() {
            "Drive not ready"
        } else {
            "Disconnected"
        }
        .into())
    }
    fn send(&self, reply: &[u8]) -> Result<()> {
        let mut bytes = reply;
        let start = now();
        while !bytes.is_empty() {
            if !connected() || now().saturating_sub(start) > 5000 {
                return Err("Disconnected".into());
            }
            let n = unsafe { media_usb_send(bytes.as_ptr(), bytes.len()) };
            if n == 0 {
                wait(1);
            } else {
                bytes = bytes.get(n..).ok_or("USB count mismatch")?;
            }
        }
        Ok(())
    }
    pub fn reply(&self, installed: bool, count: usize) {
        if self.send(&finish_reply(installed, count)).is_ok() {
            wait(100);
        }
    }
    pub fn receive(
        &self,
        writer: &mut Writer<impl Target>,
        cancel: impl Fn() -> bool,
        mut progress: impl FnMut(usize, usize) -> Result<()>,
    ) -> Result<Review> {
        let mut input = Upload::default();
        let mut buf = [0; 512];
        let mut last = now();
        let mut timeout = 120000;
        while connected() && !cancel() {
            let n = unsafe { media_usb_read(buf.as_mut_ptr(), buf.len()) };
            if n == 0 {
                if now().saturating_sub(last) > timeout {
                    return Err("USB link timed out".into());
                }
                wait(1);
                continue;
            }
            last = now();
            timeout = 5000;
            let reply = input.receive(writer, &buf[..n]);
            self.send(&reply)?;
            if let Some(e) = input.error {
                return Err(e);
            }
            if let Some(review) = input.review {
                return Ok(review);
            }
            progress(writer.received(), input.length)?;
        }
        Err(if cancel() {
            "Transfer cancelled"
        } else {
            "Disconnected"
        }
        .into())
    }
}
