//! ESP-IDF capability pools used by artwork, diagnostics and memory trials.
use super::sdk::*;
use crate::prelude::*;

#[derive(Clone, Copy)]
#[repr(u32)]
pub enum Heap {
    Byte = 0,
    Internal = 1,
    Psram = 2,
}

pub struct Stats {
    pub free: u32,
    pub largest: u32,
    pub minimum: u32,
    pub blocks: u32,
}

impl Heap {
    pub fn snapshot(self) -> Stats {
        let mut info = [0; 4];
        // SAFETY: media_heap fills exactly four u32s and retains no pointer.
        unsafe { media_heap(self as u32, info.as_mut_ptr()) };
        let [free, largest, minimum, blocks] = info;
        Stats {
            free,
            largest,
            minimum,
            blocks,
        }
    }
}

/// The ESP-IDF minimum applies until this guard leaves scope.
pub struct Monitor {
    _active: (),
}
impl Monitor {
    pub fn start() -> Result<Self> {
        // SAFETY: startup succeeds only when IDF activates the monitor.
        if unsafe { heap_caps_monitor_local_minimum_free_size_start() } == 0 {
            Ok(Self { _active: () })
        } else {
            Err("Heap monitor unavailable".into())
        }
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        // SAFETY: only a successful start can construct this unique guard.
        unsafe {
            heap_caps_monitor_local_minimum_free_size_stop();
        }
    }
}
