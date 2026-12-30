//! The generated declarations are shared with physical/graphics.c.
//! Keep each hot callback free of formatting, logging and heap queries.
use super::{DisplayStats, Lane};
use crate::platform::{heap::Heap, micros, task};
use std::sync::LazyLock;

static FRAMES: LazyLock<DisplayStats> = LazyLock::new(DisplayStats::default);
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
    FRAMES.record(bands, pixels, elapsed, flush, wait);
}

#[unsafe(no_mangle)]
extern "C" fn media_gfx_start() -> bool {
    task::start("DrawStats", 4096, 1, report).is_ok()
}

fn report() {
    let mut then = micros();
    loop {
        task::pause(5000);
        let r = FRAMES.take();
        let now = micros();
        let elapsed = now - then;
        then = now;
        let fill = FILL.take();
        let blend = BLEND.take();
        let dma = COPY.take();
        let errors = fill.errors + blend.errors + dma.errors;
        if r.frames == 0 && fill.calls == 0 && blend.calls == 0 && dma.calls == 0 && errors == 0 {
            continue;
        }
        // The display lock is released before querying the heap or serial port.
        println!(
            "PUCK-GFX us={} frames={} bands={} px={} refresh={} max={} flush={} wait={} dma={}/{} fill={}/{} blend={}/{} errors={} internal={} psram={} over60={} over30={}",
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
            Heap::Internal.snapshot().largest,
            Heap::Psram.snapshot().largest,
            r.over_60hz,
            r.over_30hz,
        );
    }
}
