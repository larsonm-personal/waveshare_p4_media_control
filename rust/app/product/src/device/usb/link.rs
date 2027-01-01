//! One exclusive TinyUSB session. A tool upload can move to the worker
//! that confirms installation. A mounted flash handle stays on its owner.
use crate::prelude::*;
use puck_update::Source;
use std::{
    ffi::{CStr, c_void},
    ptr::{self, NonNull},
    sync::{
        OnceLock,
        atomic::{
            AtomicBool, AtomicU32,
            Ordering::{AcqRel, Acquire, Release},
        },
    },
    thread,
    time::Duration,
};

#[cfg(target_os = "espidf")]
use super::sdk::*;
#[cfg(not(target_os = "espidf"))]
mod tests;
mod tx;
#[cfg(target_os = "espidf")]
mod upload;
#[cfg(not(target_os = "espidf"))]
use tests::sdk::*;

pub(super) const MEDIA_USB_EVENT_DETACHED: u32 = 0;
pub(super) const MEDIA_USB_EVENT_HOST: u32 = 1;
pub(super) const MEDIA_USB_EVENT_RETURNED: u32 = 2;
pub(super) const MEDIA_USB_EVENT_FAILED: u32 = 3;
pub(super) const MEDIA_USB_EVENT_LOCAL: u32 = 4;

static DETACHED: AtomicBool = AtomicBool::new(false);
static MEDIUM: AtomicU32 = AtomicU32::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
static DRIVER_FAILED: AtomicBool = AtomicBool::new(false);
static STORAGE_FAILED: AtomicBool = AtomicBool::new(false);

pub(super) fn event(kind: u32) {
    // One handoff per session. In particular, a later host callback
    // must never erase a failure or restart an interrupted handoff.
    let expected = match kind {
        MEDIA_USB_EVENT_DETACHED => {
            DETACHED.store(true, Release);
            return;
        }
        MEDIA_USB_EVENT_LOCAL => 0,
        MEDIA_USB_EVENT_HOST => MEDIA_USB_EVENT_LOCAL,
        MEDIA_USB_EVENT_RETURNED => MEDIA_USB_EVENT_HOST,
        _ => {
            MEDIUM.store(MEDIA_USB_EVENT_FAILED, Release);
            return;
        }
    };
    if MEDIUM
        .compare_exchange(expected, kind, AcqRel, Acquire)
        .is_err()
    {
        MEDIUM.store(MEDIA_USB_EVENT_FAILED, Release);
    }
}
fn ids(source: Source) -> Option<(u16, u16)> {
    let mut ids = [0; 3];
    // SAFETY: the adapter writes exactly three 16-bit descriptor fields.
    unsafe { media_usb_ids(ids.as_mut_ptr()) };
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
pub(super) fn check_storage() -> Result<()> {
    if STORAGE_FAILED.load(Acquire) {
        return Err("USB teardown failed. Restart the puck.".into());
    }
    Ok(())
}

// The descriptor table borrows its serial even if driver teardown fails.
// Keep the lower-case eFuse serial for the entire boot.
fn serial() -> Result<&'static CStr> {
    static SERIAL: OnceLock<[u8; 13]> = OnceLock::new();
    let mut mac = [0; 6];
    // SAFETY: the default MAC is six bytes.
    if unsafe { esp_efuse_mac_get_default(mac.as_mut_ptr()) } != 0 {
        return Err("USB unavailable".into());
    }
    let bytes = SERIAL.get_or_init(|| {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut bytes = [0; 13];
        for (i, byte) in mac.into_iter().enumerate() {
            bytes[2 * i] = HEX[usize::from(byte >> 4)];
            bytes[2 * i + 1] = HEX[usize::from(byte & 15)];
        }
        bytes
    });
    Ok(CStr::from_bytes_with_nul(bytes).expect("hexadecimal serial"))
}

struct Port;
impl Port {
    fn take() -> Result<Self> {
        if BUSY.swap(true, AcqRel) {
            return Err("USB busy".into());
        }
        let port = Self;
        if DRIVER_FAILED.load(Acquire) {
            return Err("USB driver unavailable. Restart the puck.".into());
        }
        check_storage()?;
        DETACHED.store(false, Release);
        MEDIUM.store(0, Release);
        Ok(port)
    }
}
impl Drop for Port {
    fn drop(&mut self) {
        BUSY.store(false, Release);
    }
}

/// The driver stops before the storage is released. The port is the
/// last field dropped, including on early returns from either worker.
pub struct Link<M> {
    storage: M,
    _port: Port,
}
impl<M> Link<M> {
    fn start(source: Source, mount: impl FnOnce() -> Result<M>) -> Result<Self> {
        let (vendor, product) = ids(source).ok_or("USB unavailable")?;
        let port = Port::take()?;
        let serial = serial()?;
        let storage = mount()?;
        // SAFETY: the port is exclusive and the serial lives for the boot.
        if !unsafe { media_usb_start(source == Source::Drive, vendor, product, serial.as_ptr()) } {
            return Err("USB unavailable".into());
        }
        Ok(Self {
            storage,
            _port: port,
        })
    }
}
impl<M> Drop for Link<M> {
    fn drop(&mut self) {
        // SAFETY: Link exists only after a successful driver install.
        if unsafe { tinyusb_driver_uninstall() } != 0 {
            DRIVER_FAILED.store(true, Release);
        }
    }
}

static COMPLETED: AtomicU32 = AtomicU32::new(0);

#[cfg(target_os = "espidf")]
pub(super) fn sent(bytes: u32) {
    COMPLETED.fetch_add(bytes, Release);
}

pub type Tool = Link<tx::Replies>;
impl Tool {
    pub fn open() -> Result<Self> {
        // Snapshot only after taking the exclusive port. The previous driver
        // has stopped, so no previous transfer can complete in this session.
        Self::start(Source::Usb, || {
            Ok(tx::Replies::new(COMPLETED.load(Acquire)))
        })
    }
}

pub struct Storage {
    drive: i32,
    handle: NonNull<c_void>,
}
impl Storage {
    fn mount() -> Result<Self> {
        let mut handle = ptr::null_mut();
        // SAFETY: Port excludes a second driver. A negative result owns nothing.
        let drive = unsafe { media_usb_mount() };
        if drive < 0 {
            return Err("Drive unavailable".into());
        }
        // SAFETY: this drive is mounted and handle is writable. Registration can
        // transfer a handle even if final handoff fails.
        let ready = unsafe { media_usb_storage(drive, &mut handle) };
        let Some(handle) = NonNull::new(handle) else {
            Self::unmount(drive);
            return Err("Drive unavailable".into());
        };
        let disk = Self { drive, handle };
        // The SDK may acknowledge a mount request even when its callback
        // reports a damaged filesystem. Require a completed local mount.
        if !ready || MEDIUM.load(Acquire) != MEDIA_USB_EVENT_LOCAL {
            return Err("Drive unavailable".into());
        }
        Ok(disk)
    }
    fn unmount(drive: i32) {
        // SAFETY: wear levelling has no remaining mass-storage owner.
        if unsafe { wl_unmount(drive) } != 0 {
            STORAGE_FAILED.store(true, Release);
        }
    }
}
impl Drop for Storage {
    fn drop(&mut self) {
        // TinyUSB can refuse deletion while writes are pending. Never free
        // a lower layer or remount FAT after a failed ownership transfer.
        if DRIVER_FAILED.load(Acquire) {
            STORAGE_FAILED.store(true, Release);
            return;
        }
        // SAFETY: after driver shutdown, this session owns the only live
        // handle. Uninstall MSC only after its storage has been released.
        let released = unsafe {
            tinyusb_msc_delete_storage(self.handle.as_ptr()) == 0
                && tinyusb_msc_uninstall_driver() == 0
        };
        if !released {
            STORAGE_FAILED.store(true, Release);
            return;
        }
        Self::unmount(self.drive);
    }
}

fn wait(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}
pub type Drive = Link<Storage>;
impl Drive {
    pub fn open() -> Result<Self> {
        Self::start(Source::Drive, Storage::mount)
    }
    pub fn wait_for_eject(self, cancel: impl Fn() -> bool) -> Result<()> {
        while !cancel() && connected() {
            match MEDIUM.load(Acquire) {
                MEDIA_USB_EVENT_RETURNED => {
                    wait(80);
                    // Detach, cancellation or another mount can race the SDK query.
                    let returned = || {
                        MEDIUM.load(Acquire) == MEDIA_USB_EVENT_RETURNED && connected() && !cancel()
                    };
                    if returned()
                        // SAFETY: self retains the storage throughout the query.
                        && unsafe { media_usb_returned(self.storage.handle.as_ptr()) }
                        && returned()
                    {
                        drop(self);
                        return check_storage();
                    }
                    break;
                }
                MEDIA_USB_EVENT_FAILED => break,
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
}
