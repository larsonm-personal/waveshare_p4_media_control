//! ESP-IDF parser and local GATT service for the offline probe only.
use hid_input::{
    REPORT_MAP,
    player::{Identity, Link},
};
use std::{ffi::c_void, sync::Mutex};

type Handle = *mut c_void;
unsafe extern "C" {
    fn media_hid_parse(data: *const u8, len: usize, output: Handle) -> bool;
    fn media_hid_start(data: *const u8, len: u16) -> bool;
    fn media_hid_read_map(dst: *mut u8, length: u16) -> u16;
    fn media_hid_connected() -> bool;
    fn media_hid_connect(handle: u16, kind: u8, address: *const u8, peripheral: bool) -> bool;
    fn media_hid_disconnect(handle: u16) -> bool;
    fn media_hid_encrypt(handle: u16, enabled: bool);
    fn media_hid_trusted(handle: u16, kind: u8, address: *const u8) -> bool;
    fn media_hid_sample(id: u8) -> bool;
    fn media_hid_notify(handle: u16, attribute: u16, value: u8) -> bool;
}

type Input = (u8, u8, u16);

#[derive(Default)]
struct ReportMap {
    inputs: Vec<Input>,
    unexpected_output: bool,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn media_hid_parsed(output: Handle, id: u8, page: u8, len: u16, input: bool) {
    // SAFETY: parse invokes this synchronously while output is exclusively borrowed.
    let reports = unsafe { &mut *output.cast::<ReportMap>() };
    if input {
        reports.inputs.push((id, page, len));
    } else {
        reports.unexpected_output = true;
    }
}

pub fn parse(data: &[u8]) -> Vec<Input> {
    let mut reports = ReportMap::default();
    // SAFETY: the SDK frees the map before returning and retains no pointers.
    assert!(unsafe {
        media_hid_parse(
            data.as_ptr(),
            data.len(),
            std::ptr::from_mut(&mut reports).cast(),
        )
    });
    // Run probe assertions after the SDK releases the parsed map.
    assert!(!reports.unexpected_output, "expected input reports only");
    reports.inputs
}

#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub struct Notification {
    pub count: u32,
    pub handle: u16,
    pub attribute: u16,
    pub value: u8,
}
static LAST: Mutex<Notification> = Mutex::new(Notification {
    count: 0,
    handle: 0,
    attribute: 0,
    value: 0,
});

#[unsafe(no_mangle)]
extern "C" fn media_hid_capture(handle: u16, attribute: u16, value: u8) {
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *last = Notification {
        count: last.count.wrapping_add(1),
        handle,
        attribute,
        value,
    };
}

pub fn last() -> Notification {
    *LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub struct Device(());
impl Device {
    // The only caller is app_main. No host, controller or other task can drive
    // the fixture while Rust is borrowing the test device.
    pub fn start() -> Self {
        // SAFETY: REPORT_MAP has static storage for the lifetime of the SDK.
        assert!(unsafe {
            media_hid_start(REPORT_MAP.as_ptr(), REPORT_MAP.len().try_into().unwrap())
        });
        Self(())
    }
    pub fn connected(&self) -> bool {
        // SAFETY: Device exists only after the SDK has installed the test service.
        unsafe { media_hid_connected() }
    }
    pub fn map(&mut self) -> (u16, Vec<u8>) {
        let mut data = vec![0; REPORT_MAP.len()];
        // SAFETY: the buffer is writable for length bytes and is never retained.
        let first =
            unsafe { media_hid_read_map(data.as_mut_ptr(), data.len().try_into().unwrap()) };
        assert_ne!(first, 0);
        (first, data)
    }
    pub fn connect(&mut self, handle: u16, peer: Identity, peripheral: bool) {
        // SAFETY: the SDK shim copies all six address bytes synchronously.
        assert!(unsafe { media_hid_connect(handle, peer.kind, peer.address.as_ptr(), peripheral) });
    }
    pub fn disconnect(&mut self, handle: u16) {
        // SAFETY: this task owns the fixture and the adapter checks for a matching
        // live link before invoking its listener.
        assert!(unsafe { media_hid_disconnect(handle) });
    }
    pub fn encrypt(&mut self, handle: u16, enabled: bool) {
        // SAFETY: only this task updates the test link table.
        unsafe { media_hid_encrypt(handle, enabled) };
    }
    pub fn sample(&mut self, id: u8) -> Notification {
        let before = last().count;
        // SAFETY: the service is initialized and copies a neutral one-byte report
        // before returning.
        assert!(unsafe { media_hid_sample(id) });
        let result = last();
        assert_eq!(result.count, before.wrapping_add(1));
        assert_eq!(result.value, 0);
        assert_ne!(result.attribute, 0);
        result
    }
}
impl Link for Device {
    fn trusted(&self, handle: u16, peer: Identity) -> bool {
        // SAFETY: the link comparison only reads the six-byte address.
        unsafe { media_hid_trusted(handle, peer.kind, peer.address.as_ptr()) }
    }
    fn notify(&mut self, handle: u16, attribute: u16, value: u8) -> bool {
        // SAFETY: the initialized service owns the link. The adapter allocates and
        // transfers its own one-byte notification.
        unsafe { media_hid_notify(handle, attribute, value) }
    }
}
