//! The desktop build exercises the real ownership code against an SDK
//! double. No physical volume, USB port or firmware credentials are used.
use super::*;

pub(super) mod sdk {
    use super::*;
    use std::{ffi::c_char, sync::Mutex};

    pub static CALLS: Mutex<Vec<&str>> = Mutex::new(Vec::new());
    pub static FAIL: Mutex<&str> = Mutex::new("");
    fn call(name: &'static str) -> bool {
        CALLS.lock().unwrap().push(name);
        *FAIL.lock().unwrap() != name
    }
    pub unsafe fn media_usb_ids(out: *mut u16) {
        // SAFETY: ids supplies three aligned u16 slots, as required by the USB
        // adapter.
        unsafe { out.cast::<[u16; 3]>().write([1, 2, 3]) };
    }
    pub unsafe fn esp_efuse_mac_get_default(out: *mut u8) -> i32 {
        // SAFETY: serial supplies six writable bytes for the base MAC.
        unsafe { out.cast::<[u8; 6]>().write([0, 1, 0x2a, 0xb4, 0x5f, 0xff]) };
        0
    }
    pub unsafe fn media_usb_start(
        msc: bool,
        vendor: u16,
        product: u16,
        serial: *const c_char,
    ) -> bool {
        // SAFETY: the driver caller supplies a NUL-terminated serial for the whole
        // session.
        assert_eq!(unsafe { CStr::from_ptr(serial) }, c"00012ab45fff");
        assert_eq!((vendor, product), (1, if msc { 3 } else { 2 }));
        call("start")
    }
    pub unsafe fn tinyusb_driver_uninstall() -> i32 {
        i32::from(!call("stop"))
    }
    pub unsafe fn media_usb_mount() -> i32 {
        if call("mount") { 17 } else { -1 }
    }
    pub unsafe fn media_usb_storage(drive: i32, out: *mut *mut c_void) -> bool {
        assert_eq!(drive, 17);
        if !call("register") {
            return false;
        }
        // SAFETY: mount supplies one output handle. The test double only compares
        // this sentinel, never dereferences it.
        unsafe { out.write(ptr::dangling_mut()) };
        call("handoff")
    }
    pub unsafe fn media_usb_returned(handle: *mut c_void) -> bool {
        assert_eq!(handle, ptr::dangling_mut());
        call("check")
    }
    pub unsafe fn tinyusb_msc_delete_storage(handle: *mut c_void) -> i32 {
        assert_eq!(handle, ptr::dangling_mut());
        i32::from(!call("delete"))
    }
    pub unsafe fn tinyusb_msc_uninstall_driver() -> i32 {
        i32::from(!call("uninstall"))
    }
    pub unsafe fn wl_unmount(drive: i32) -> i32 {
        assert_eq!(drive, 17);
        i32::from(!call("unmount"))
    }
}

#[test]
fn ownership_round_trip_and_failed_transfers() {
    use sdk::{CALLS, FAIL};
    fn sendable<T: Send>() {}
    sendable::<Tool>();
    assert!(!enabled(Source::Lan));
    let tool = Tool::open().unwrap();
    assert!(Drive::open().is_err());
    event(MEDIA_USB_EVENT_DETACHED);
    assert!(!connected());
    drop(tool);
    assert_eq!(*CALLS.lock().unwrap(), ["start", "stop"]);

    // A failed tool stop only disables USB. Ordinary settings still have
    // their own FAT volume and a tool upload never acquired it.
    *FAIL.lock().unwrap() = "stop";
    drop(Tool::open().unwrap());
    assert!(Drive::open().is_err());
    assert!(check_storage().is_ok());
    DRIVER_FAILED.store(false, Release);

    let complete = [
        "mount",
        "register",
        "handoff",
        "start",
        "check",
        "stop",
        "delete",
        "uninstall",
        "unmount",
    ];
    *FAIL.lock().unwrap() = "";
    CALLS.lock().unwrap().clear();
    let drive = Drive::open().unwrap();
    assert!(connected());
    event(MEDIA_USB_EVENT_RETURNED);
    assert_ne!(MEDIUM.load(Acquire), MEDIA_USB_EVENT_RETURNED);
    event(MEDIA_USB_EVENT_HOST);
    event(MEDIA_USB_EVENT_RETURNED);
    drive.wait_for_eject(|| false).unwrap();
    assert_eq!(*CALLS.lock().unwrap(), complete);

    for (failure, cleanup) in [
        ("mount", &[][..]),
        ("register", &["unmount"][..]),
        ("handoff", &["delete", "uninstall", "unmount"][..]),
        ("start", &["delete", "uninstall", "unmount"][..]),
    ] {
        *FAIL.lock().unwrap() = failure;
        CALLS.lock().unwrap().clear();
        assert!(Drive::open().is_err());
        let calls = CALLS.lock().unwrap();
        let at = calls.iter().position(|name| *name == failure).unwrap();
        assert_eq!(&calls[at + 1..], cleanup);
        assert!(check_storage().is_ok());
    }

    // In particular, a failed deletion with pending writes must never
    // unmount wear levelling or let the next task reopen FAT.
    for (at, &failure) in complete.iter().enumerate().skip(5) {
        *FAIL.lock().unwrap() = failure;
        CALLS.lock().unwrap().clear();
        let drive = Drive::open().unwrap();
        event(MEDIA_USB_EVENT_HOST);
        event(MEDIA_USB_EVENT_RETURNED);
        assert!(drive.wait_for_eject(|| false).is_err());
        assert!(check_storage().is_err());
        assert!(Tool::open().is_err());
        assert_eq!(&*CALLS.lock().unwrap(), &complete[..=at]);
        // Simulated reboot.
        DRIVER_FAILED.store(false, Release);
        STORAGE_FAILED.store(false, Release);
    }
}
