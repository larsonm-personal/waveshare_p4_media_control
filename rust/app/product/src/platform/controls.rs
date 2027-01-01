use super::sdk::*;
#[cfg(feature = "panel-stats")]
use crate::device::graphics::DisplaySpan as Span;
#[cfg(not(feature = "panel-stats"))]
use crate::device::timing::Span;
use crate::prelude::*;
use std::{
    ptr::{self, NonNull},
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
    #[cfg(feature = "panel-stats")]
    crate::device::input_stats::EDGES.record(step, super::micros() as u32);
    if step == 0 {
        POWER.store(true, Release);
    } else {
        STEPS.fetch_add(step, AcqRel);
    }
    if let Some(counter) = EPOCH.get() {
        counter.fetch_add(1, AcqRel);
    }
}
/// The boot task publishes EPOCH after the static semaphore exists.
pub struct Doorbell;
impl Doorbell {
    pub fn signal(&self) {
        if EPOCH.get().is_some() {
            // SAFETY: the semaphore lives until reboot. Interrupts use the
            // separate FromISR adapter in controls.c.
            unsafe { media_dial_signal() };
        }
    }
    pub fn wait(&self, ms: u32) {
        if EPOCH.get().is_some() {
            // SAFETY: the semaphore is initialized and the wait runs on a task.
            unsafe { media_dial_wait(ms) };
        }
    }
}
pub fn from_display() {
    DISPLAY_PENDING.store(true, Release);
    Doorbell.signal();
}

/// LVGL's recursive mutex must be released by the acquiring FreeRTOS task.
#[must_use]
pub struct DisplayLock {
    _task: std::marker::PhantomData<*mut ()>,
    _span: Span,
}
impl DisplayLock {
    #[cfg(feature = "panel-stats")]
    pub(crate) fn acquired_at(&self) -> u64 {
        self._span.acquired_at()
    }

    pub fn take() -> Self {
        #[cfg(not(feature = "panel-stats"))]
        let mut span = Span::new("display");
        #[cfg(feature = "panel-stats")]
        let mut span = Span::new();
        // SAFETY: -1 requests the board's recursive lock without a timeout.
        // Return a non-Send guard only once this task owns the lock.
        assert!(unsafe { knob_board_display_lock(-1) });
        span.acquired();
        Self {
            _task: std::marker::PhantomData,
            _span: span,
        }
    }
}
impl Drop for DisplayLock {
    fn drop(&mut self) {
        // SAFETY: exactly one release on the acquiring task per guard.
        unsafe { knob_board_display_unlock() }
    }
}

/// The board owns this LVGL display until reboot. Only startup can
/// construct a handle and it stays on the installing task.
pub struct BoardDisplay(NonNull<std::ffi::c_void>);
impl BoardDisplay {
    pub(crate) fn raw(&self) -> Handle {
        self.0.as_ptr()
    }
}

pub fn start(power_key: bool) -> Result<BoardDisplay> {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, AcqRel) {
        return Err("Board already started".into());
    }
    // SAFETY: the boot task initializes the board once, before any worker.
    if unsafe { knob_board_prepare() } != 0 {
        return Err("Board setup failed".into());
    }
    // SAFETY: NULL selects the board defaults. The board retains ownership.
    let raw = unsafe { knob_board_display_start(ptr::null_mut()) };
    let display = NonNull::new(raw).ok_or("Display startup failed")?;
    // SAFETY: prepare installed the GPIO driver. The adapter creates its
    // static semaphore before enabling the interrupt callbacks.
    unsafe { media_dial_start(power_key) };
    EPOCH.get_or_init(|| Arc::new(AtomicU32::new(1)));

    // SAFETY: external RAM is available. Keep internal RAM for RTOS
    // stacks, networking and DMA by preferring PSRAM for allocations.
    unsafe { heap_caps_malloc_extmem_enable(0) };
    // SAFETY: the display has started and 40 is a valid percentage.
    if unsafe { knob_board_display_brightness_set(40) } != 0 {
        return Err("Display unavailable".into());
    }
    if media_storage_init() != 0 {
        return Err("Cannot start settings storage".into());
    }
    Ok(BoardDisplay(display))
}

pub struct Refresh(Option<NonNull<std::ffi::c_void>>);
impl Refresh {
    pub fn setup(display: &BoardDisplay, _guard: &DisplayLock) -> Self {
        #[cfg(feature = "timing")]
        // SAFETY: the watch lives as long as the display. LVGL is locked.
        unsafe {
            media_lv_watch(display.raw());
        }
        // SAFETY: the board retains the display and its refresh timer for
        // this boot. The adapter can return null when no timer is installed.
        Self(NonNull::new(unsafe {
            media_dial_timers(display.raw(), 8, 16)
        }))
    }
    pub fn ready(&self, _guard: &DisplayLock) {
        if let Some(timer) = self.0 {
            // SAFETY: only the locked display owner can use the retained timer.
            unsafe { lv_timer_ready(timer.as_ptr()) };
        }
    }
}
