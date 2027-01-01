//! The generated declarations are shared with physical/graphics.c.
//! Keep each hot callback free of formatting, logging and heap queries.
use super::{DisplayStats, Lane, Window, latency::Probe};
use crate::platform::{heap::Heap, micros, task};
use std::sync::{LazyLock, Mutex, OnceLock};

static FRAMES: OnceLock<DisplayStats> = OnceLock::new();
static PROBE: LazyLock<Mutex<Probe>> = LazyLock::new(Mutex::default);

pub(crate) struct DisplaySpan {
    start: u64,
    acquired: u64,
}

impl DisplaySpan {
    pub(crate) fn new() -> Self {
        Self {
            start: micros(),
            acquired: 0,
        }
    }

    pub(crate) fn acquired(&mut self) {
        self.acquired = micros();
    }

    pub(crate) fn acquired_at(&self) -> u64 {
        self.acquired
    }
}

impl Drop for DisplaySpan {
    fn drop(&mut self) {
        // The guard releases the display before dropping this field.
        let end = micros();
        PROBE
            .lock()
            .unwrap()
            .locks
            .record(self.acquired - self.start, end - self.acquired);
    }
}

pub(crate) fn contact(down: bool) {
    let now = micros();
    PROBE.lock().unwrap().contact(down, now);
}

pub(crate) fn publish(acquired: u64, changed: bool) {
    let now = micros();
    PROBE.lock().unwrap().publish(acquired, now, changed);
}

static FILL: LazyLock<Lane> = LazyLock::new(Lane::default);
static BLEND: LazyLock<Lane> = LazyLock::new(Lane::default);
static COPY: LazyLock<Lane> = LazyLock::new(Lane::default);

#[unsafe(no_mangle)]
extern "C" fn media_gfx_fill(result: i32, pixels: u32) {
    FILL.submitted(result, pixels);
}

#[unsafe(no_mangle)]
extern "C" fn media_gfx_blend(result: i32, pixels: u32) {
    BLEND.submitted(result, pixels);
}

#[unsafe(no_mangle)]
extern "C" fn media_gfx_copy(result: i32, pixels: u32) {
    COPY.submitted(result, pixels);
}

#[unsafe(no_mangle)]
extern "C" fn media_gfx_frame(bands: u32, pixels: u32, elapsed: u32, flush: u32, wait: u32) {
    if let Some(stats) = FRAMES.get() {
        if bands != 0 {
            let now = micros();
            PROBE.lock().unwrap().complete(now);
        }
        stats.record(bands, pixels, elapsed, flush, wait);
    }
}

#[unsafe(no_mangle)]
extern "C" fn media_gfx_start() -> bool {
    let (Some(active), Some(spare)) = (Window::new(), Window::new()) else {
        return false;
    };
    if FRAMES.set(DisplayStats(Mutex::new(active))).is_err() {
        return false;
    }
    task::start("DrawStats", 6144, 1, move || report(spare)).is_ok()
}

fn report(mut window: Window) {
    let stats = FRAMES.get().unwrap();
    let mut inputs = crate::device::input_stats::Reporter::default();
    let mut then = micros();
    loop {
        task::pause(5000);
        stats.take(&mut window);
        let now = micros();
        let elapsed = now - then;
        then = now;
        let (locks, mut presses) = PROBE.lock().unwrap().take(now);
        if presses.active() {
            let distribution = presses.distribution();
            println!("PUCK-PRESS us={} {} {}", elapsed, presses, distribution);
        }
        if let Some(window) = inputs.drain(&crate::device::input_stats::EDGES) {
            println!("PUCK-INPUT us={} {}", elapsed, window);
        }
        let fill = FILL.take();
        let blend = BLEND.take();
        let dma = COPY.take();
        let errors = fill.errors + blend.errors + dma.errors;
        let distribution = window.distribution();
        let r = &window.total;
        if r.frames == 0 && fill.calls == 0 && blend.calls == 0 && dma.calls == 0 && errors == 0 {
            continue;
        }
        // The display lock is released before querying the heap or serial port.
        let internal = Heap::Internal.snapshot();
        let psram = Heap::Psram.snapshot();
        println!(
            "PUCK-GFX us={} frames={} bands={} px={} refresh={} max={} flush={} wait={} dma={}/{} fill={}/{} blend={}/{} errors={} internal={} psram={} over60={} over30={} {} free={} psfree={} {}",
            elapsed,
            r.frames,
            r.bands,
            r.pixels,
            r.elapsed,
            r.worst,
            r.flush,
            r.wait,
            dma.calls,
            dma.pixels,
            fill.calls,
            fill.pixels,
            blend.calls,
            blend.pixels,
            errors,
            internal.largest,
            psram.largest,
            r.over_60hz,
            r.over_30hz,
            distribution,
            internal.free,
            psram.free,
            locks,
        );
    }
}
