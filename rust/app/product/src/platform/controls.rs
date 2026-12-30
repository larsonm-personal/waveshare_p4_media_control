use super::sdk::*;
use crate::{device::timing::Span, prelude::*};
use std::{
    ptr,
    sync::{
        Arc, OnceLock,
        atomic::{
            AtomicBool, AtomicI32, AtomicU32,
            Ordering::{AcqRel, Acquire, Release},
        },
    },
};

static STEPS: AtomicI32 = AtomicI32::new(0);
static POWER: AtomicBool = AtomicBool::new(false);
static EPOCH: OnceLock<Arc<AtomicU32>> = OnceLock::new();
pub static DISPLAY_PENDING: AtomicBool = AtomicBool::new(false);
pub fn epoch() -> &'static Arc<AtomicU32> {
    EPOCH.get().expect("controls initialized")
}
pub fn takeover() {
    epoch().fetch_add(1, AcqRel);
}
pub fn pending() -> bool {
    STEPS.load(Acquire) != 0
}
pub fn power() -> bool {
    POWER.swap(false, AcqRel)
}
pub fn steps() -> i32 {
    STEPS.swap(0, AcqRel)
}
pub(super) fn edge(step: i32) {
    // Interrupt handler. Only lock-free atomics, no allocation or logging.
    if step == 0 {
        POWER.store(true, Release);
    } else {
        STEPS.fetch_add(step, AcqRel);
    }
    if let Some(counter) = EPOCH.get() {
        counter.fetch_add(1, AcqRel);
    }
}
pub struct Doorbell;
impl Doorbell {
    pub fn signal(&self) {
        unsafe {
            media_dial_signal();
        }
    }
    pub fn wait(&self, ms: u32) {
        unsafe {
            media_dial_wait(ms);
        }
    }
}
pub fn from_display() {
    DISPLAY_PENDING.store(true, Release);
    Doorbell.signal();
}

pub struct DisplayLock {
    _span: Span,
}
impl DisplayLock {
    pub fn take() -> Self {
        let mut span = Span::new("display");
        assert!(unsafe { knob_board_display_lock(-1) });
        span.acquired();
        Self { _span: span }
    }
}
impl Drop for DisplayLock {
    fn drop(&mut self) {
        unsafe { knob_board_display_unlock() }
    }
}

pub fn start(power_key: bool) -> Result<Handle> {
    if unsafe { knob_board_prepare() } != 0 {
        return Err("Board setup failed".into());
    }
    let display = unsafe { knob_board_display_start(ptr::null_mut()) };
    if display.is_null() {
        return Err("Display startup failed".into());
    }
    EPOCH.get_or_init(|| Arc::new(AtomicU32::new(1)));
    unsafe {
        media_dial_start(power_key);
    }
    Ok(display)
}
pub fn configure() -> Result<()> {
    // Keep internal RAM available for RTOS stacks, networking and DMA.
    unsafe {
        heap_caps_malloc_extmem_enable(0);
    }
    if unsafe { knob_board_display_brightness_set(40) } != 0 {
        return Err("Display unavailable".into());
    }
    if unsafe { nvs_flash_init() } != 0 {
        return Err("Cannot start settings storage".into());
    }
    Ok(())
}

pub struct Refresh(Handle);
impl Refresh {
    /// # Safety
    /// The display must remain live and locked for timer configuration.
    pub unsafe fn setup(display: Handle) -> Self {
        #[cfg(feature = "timing")]
        unsafe {
            media_lv_watch(display);
        }
        Self(unsafe { media_dial_timers(display, 8, 16) })
    }
    pub fn ready(&self) {
        if !self.0.is_null() {
            unsafe {
                lv_timer_ready(self.0);
            }
        }
    }
}
