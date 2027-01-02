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
    #[cfg(feature = "timing")]
    NoLabels,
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
    use crate::platform::{heap::Heap, micros, task};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};

    // Sample the room's own high-water mark after the measured work.
    // Only a diagnostic read pays for the stack scan. No task handle
    // crosses the queue or outlives its task.
    static ROOM_LEFT: AtomicU32 = AtomicU32::new(0);
    pub fn request_room_stack() {
        ROOM_LEFT.store(u32::MAX, Ordering::Relaxed);
    }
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
    }
    const LIMIT: usize = 1024;
    static TRACE: Mutex<Trace> = Mutex::new(Trace {
        samples: Vec::new(),
        dropped: 0,
        draining: false,
        mode: Art::Normal,
    });
    pub fn next_art(mode: &str) {
        if mode.is_empty() {
            return;
        }
        TRACE.lock().unwrap().mode = match mode {
            "ahead" => Art::Ahead,
            "extra" => Art::Extra,
            "wide" => Art::Wide,
            "no-labels" => Art::NoLabels,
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
        pub fn after_wait(name: &'static str, queued: u64) -> Self {
            let mut span = Self::new(name);
            span.wait = span.start.wrapping_sub(queued as u32);
            span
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
                if self.name == "state" && ROOM_LEFT.load(Ordering::Relaxed) == u32::MAX {
                    ROOM_LEFT.store(task::stack_left(), Ordering::Relaxed);
                }
                self.name = "";
            }
        }
    }
    impl Drop for Span {
        fn drop(&mut self) {
            self.finish();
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
        let (mut samples, dropped) = {
            let mut trace = TRACE.lock().unwrap();
            if trace.draining {
                return;
            }
            trace.draining = true;
            (
                std::mem::take(&mut trace.samples),
                std::mem::take(&mut trace.dropped),
            )
        };
        println!("PK-TIME begin {} {} {}", samples.len(), dropped, clock());
        for s in samples.drain(..) {
            println!("PK-T {} {} {} {}", s.name, s.start, s.elapsed, s.detail);
        }
        for (name, pool) in [
            ("byte", Heap::Byte),
            ("internal", Heap::Internal),
            ("psram", Heap::Psram),
        ] {
            let stats = pool.snapshot();
            println!(
                "PK-MEM {name} {} {} {} {}",
                stats.free, stats.largest, stats.minimum, stats.blocks
            );
        }
        println!("PK-STACK room {}", ROOM_LEFT.load(Ordering::Relaxed));
        println!("PK-STACK web {}", task::stack_left());
        task::worker_stacks(|name, left| println!("PK-STACK {name} {left}"));
        println!("PK-TIME end");
        let mut trace = TRACE.lock().unwrap();
        trace.samples = samples;
        trace.draining = false;
    }
}
