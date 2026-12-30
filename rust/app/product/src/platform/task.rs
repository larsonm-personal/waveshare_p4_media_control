//! Transfer one owned job to a FreeRTOS task. No borrowed stack
//! references or LVGL pointers may escape the calling task.
use super::sdk::*;
use crate::prelude::*;
use std::{
    ffi::CString,
    sync::atomic::{AtomicPtr, Ordering},
};

type Job = Box<dyn FnOnce() + Send>;
pub fn start(
    name: &str,
    stack: u32,
    priority: u32,
    work: impl FnOnce() + Send + 'static,
) -> Result<()> {
    let task = CString::new(name).map_err(|_| "Invalid task name")?;
    let job: Box<Job> = Box::new(Box::new(work));
    let p = Box::into_raw(job);
    // SAFETY: xTaskCreate copies the task name. Exactly one side regains
    // ownership of p, depending on whether the task could be started.
    if !unsafe { media_task_start(p.cast(), task.as_ptr(), stack, priority) } {
        // SAFETY: a failed create never schedules entry. Reclaim the exact
        // outer Box allocated above and drop the captured work once.
        unsafe {
            drop(Box::from_raw(p));
        }
        return Err("Cannot start worker".into());
    }
    Ok(())
}
pub(super) unsafe fn run(context: Handle) {
    // SAFETY: entry passes the unique pointer produced by start on success.
    let job = unsafe { Box::from_raw(context.cast::<Job>()) };
    job();
}
pub fn pause(ms: u32) {
    // SAFETY: called from a running task. The adapter delays at least one tick.
    unsafe {
        media_task_pause(ms);
    }
}
pub fn restart() -> ! {
    // SAFETY: IDF restarts the chip from task context and never returns.
    unsafe { esp_restart() }
}
pub fn stack_left() -> u32 {
    // SAFETY: null selects the calling task, whose stack is live.
    unsafe { uxTaskGetStackHighWaterMark(std::ptr::null_mut()) }
}
/// Only permanent tasks register a notification target.
#[derive(Default)]
pub struct Wake(AtomicPtr<std::ffi::c_void>);
impl Wake {
    pub const fn new() -> Self {
        Self(AtomicPtr::new(std::ptr::null_mut()))
    }
    /// # Safety
    /// The current task must stay alive until the last sender is gone.
    /// A deleted FreeRTOS task handle can be reused for a different task.
    pub unsafe fn bind(&self) {
        // SAFETY: the caller is executing on the task to be notified.
        let task = unsafe { xTaskGetCurrentTaskHandle() };
        self.0.store(task, Ordering::Release);
        #[cfg(feature = "timing")]
        if !WORKERS.iter().any(|slot| {
            slot.compare_exchange(
                std::ptr::null_mut(),
                task,
                Ordering::Release,
                Ordering::Relaxed,
            )
            .is_ok()
        }) {
            println!("PK-STACK overflow");
        }
    }
    pub fn signal(&self) {
        // SAFETY: bind promises a live task. The adapter ignores a signal
        // before binding, when the initial handle is still null.
        unsafe {
            media_task_notify(self.0.load(Ordering::Acquire));
        }
    }
    pub fn wait(&self, ms: u32) -> bool {
        // SAFETY: waits only on the current task's notification slot.
        unsafe { media_task_wait(ms) != 0 }
    }
}

// Each permanent equipment worker publishes its handle once at startup.
// The timing reader can run concurrently with another worker starting.
#[cfg(feature = "timing")]
static WORKERS: [AtomicPtr<std::ffi::c_void>; 7] =
    [const { AtomicPtr::new(std::ptr::null_mut()) }; 7];

#[cfg(feature = "timing")]
pub(crate) fn worker_stacks(mut visit: impl FnMut(&str, u32)) {
    for slot in &WORKERS {
        let task = slot.load(Ordering::Acquire);
        if task.is_null() {
            continue;
        }
        // SAFETY: only permanent tasks are registered in bind. FreeRTOS
        // owns the name buffer for the entire lifetime of that task.
        let raw = unsafe { pcTaskGetName(task) };
        // SAFETY: the task name is a NUL-terminated array in its control block.
        let name = unsafe { std::ffi::CStr::from_ptr(raw) }.to_string_lossy();
        // SAFETY: the published task and its stack remain live until reboot.
        let left = unsafe { uxTaskGetStackHighWaterMark(task) };
        visit(&name, left);
    }
}
