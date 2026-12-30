//! Timing instrumentation lives only in the emulator diagnostic image.
//! Events contain tags, intervals and counts, never room or network data.
#[cfg(all(feature = "timing", feature = "board", target_os = "espidf"))]
compile_error!("Timing is restricted to emulator builds");
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Art {
    #[default]
    Normal,
    Ahead,
    Extra,
    Wide,
    Pressure,
    Partial,
}
#[cfg(not(all(feature = "timing", target_os = "espidf")))]
mod disabled {
    pub struct Span;
    impl Span {
        pub fn new(_: &'static str) -> Self {
            Self
        }
        pub fn acquired(&mut self) {}
        pub fn finish(&mut self) {}
    }
    pub fn mark(_: &'static str, _: u32) {}
    pub fn watch_task() {}
    pub fn art() -> super::Art {
        super::Art::Normal
    }
    pub fn packet(_: &[u8], _: u16) {}
}
#[cfg(not(all(feature = "timing", target_os = "espidf")))]
pub use disabled::*;
#[cfg(all(feature = "timing", target_os = "espidf"))]
pub use enabled::*;
#[cfg(all(feature = "timing", target_os = "espidf"))]
mod enabled {
    use super::Art;
    use crate::platform::{heap::Heap, micros, sdk::*};
    use std::sync::Mutex;
    #[derive(Copy, Clone)]
    struct Sample {
        name: &'static str,
        start: u32,
        elapsed: u32,
        detail: u32,
    }
    struct Trace {
        samples: Vec<Sample>,
        dropped: u32,
        draining: bool,
        mode: Art,
        tasks: [usize; 7],
    }
    const LIMIT: usize = 1024;
    static TRACE: Mutex<Trace> = Mutex::new(Trace {
        samples: Vec::new(),
        dropped: 0,
        draining: false,
        mode: Art::Normal,
        tasks: [0; 7],
    });
    pub fn next_art(mode: &str) {
        if mode.is_empty() {
            return;
        }
        TRACE.lock().unwrap().mode = match mode {
            "ahead" => Art::Ahead,
            "extra" => Art::Extra,
            "wide" => Art::Wide,
            "pressure" => Art::Pressure,
            "partial" => Art::Partial,
            _ => Art::Normal,
        };
    }
    pub fn art() -> Art {
        TRACE.lock().unwrap().mode
    }
    fn clock() -> u32 {
        micros() as u32
    }
    fn record(name: &'static str, start: u32, elapsed: u32, detail: u32) {
        let mut trace = TRACE.lock().unwrap();
        if trace.draining {
            return;
        }
        if trace.samples.len() >= LIMIT {
            trace.dropped += 1;
            return;
        }
        if trace.samples.capacity() == 0 {
            trace.samples.reserve_exact(LIMIT);
        }
        trace.samples.push(Sample {
            name,
            start,
            elapsed,
            detail,
        });
    }
    pub fn mark(name: &'static str, detail: u32) {
        record(name, clock(), 0, detail);
    }
    pub struct Span {
        name: &'static str,
        start: u32,
        wait: u32,
    }
    impl Span {
        pub fn new(name: &'static str) -> Self {
            Self {
                name,
                start: clock(),
                wait: 0,
            }
        }
        pub fn acquired(&mut self) {
            let t = clock();
            self.wait = t.wrapping_sub(self.start);
            self.start = t;
        }
        pub fn finish(&mut self) {
            if !self.name.is_empty() {
                record(
                    self.name,
                    self.start,
                    clock().wrapping_sub(self.start),
                    self.wait,
                );
                self.name = "";
            }
        }
    }
    impl Drop for Span {
        fn drop(&mut self) {
            self.finish();
        }
    }
    pub fn watch_task() {
        let mut trace = TRACE.lock().unwrap();
        if let Some(task) = trace.tasks.iter_mut().find(|t| **t == 0) {
            *task = unsafe { xTaskGetCurrentTaskHandle() } as usize;
        } else {
            println!("PK-STACK overflow");
        }
    }
    pub fn packet(ip: &[u8], port: u16) {
        if ip.len() < 40 || ip[0] >> 4 != 4 || ip[9] != 6 {
            return;
        }
        let word = |i: usize| u16::from_be_bytes([ip[i], ip[i + 1]]);
        let offset = usize::from(ip[0] & 15) * 4;
        if usize::from(word(2)) != ip.len()
            || word(6) & 0x3fff != 0
            || offset < 20
            || offset + 20 > ip.len()
            || word(offset) == port
        {
            return;
        }
        let header = (ip[offset + 12] >> 4) as usize * 4;
        if header >= 20 && offset + header < ip.len() {
            mark(
                "tx",
                (u32::from(word(offset + 2)) << 16) | (ip.len() - offset - header) as u32,
            );
        }
    }
    pub fn drain() {
        let (mut samples, dropped, tasks) = {
            let mut trace = TRACE.lock().unwrap();
            if trace.draining {
                return;
            }
            trace.draining = true;
            (
                std::mem::take(&mut trace.samples),
                std::mem::take(&mut trace.dropped),
                trace.tasks,
            )
        };
        println!("PK-TIME begin {} {} {}", samples.len(), dropped, clock());
        for s in samples.drain(..) {
            println!("PK-T {} {} {} {}", s.name, s.start, s.elapsed, s.detail);
        }
        for (name, pool) in [("byte", Heap::Byte), ("internal", Heap::Internal)] {
            let stats = pool.snapshot();
            println!(
                "PK-MEM {name} {} {} {} {}",
                stats.free, stats.largest, stats.minimum, stats.blocks
            );
        }
        println!("PK-STACK web {}", unsafe {
            uxTaskGetStackHighWaterMark(std::ptr::null_mut())
        });
        for task in tasks.into_iter().filter(|&t| t != 0) {
            let task = task as Handle;
            let name = unsafe { std::ffi::CStr::from_ptr(pcTaskGetName(task)) }.to_string_lossy();
            println!("PK-STACK {name} {}", unsafe {
                uxTaskGetStackHighWaterMark(task)
            });
        }
        println!("PK-TIME end");
        let mut trace = TRACE.lock().unwrap();
        trace.samples = samples;
        trace.draining = false;
    }
}
