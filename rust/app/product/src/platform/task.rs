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
        unsafe {
            drop(Box::from_raw(p));
        }
        return Err("Cannot start worker".into());
    }
    Ok(())
}
pub(super) unsafe fn run(context: Handle) {
    let job = unsafe { Box::from_raw(context.cast::<Job>()) };
    job();
}
pub fn pause(ms: u32) {
    unsafe {
        media_task_pause(ms);
    }
}
pub fn restart() -> ! {
    unsafe { esp_restart() }
}
pub fn stack_left() -> u32 {
    unsafe { uxTaskGetStackHighWaterMark(std::ptr::null_mut()) }
}
/// Only permanent tasks register a notification target.
#[derive(Default)]
pub struct Wake(AtomicPtr<std::ffi::c_void>);
impl Wake {
    pub const fn new() -> Self {
        Self(AtomicPtr::new(std::ptr::null_mut()))
    }
    pub fn bind(&self) {
        self.0
            .store(unsafe { xTaskGetCurrentTaskHandle() }, Ordering::Release);
    }
    pub fn signal(&self) {
        unsafe {
            media_task_notify(self.0.load(Ordering::Acquire));
        }
    }
    pub fn wait(&self, ms: u32) -> bool {
        unsafe { media_task_wait(ms) != 0 }
    }
}
