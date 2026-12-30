//! Opt-in physical display trial. LVGL publishes a whole non-empty
//! refresh at a time. PPA and DMA submit on other tasks and must never
//! block on the reporting thread.
use std::sync::{
    Mutex,
    atomic::{AtomicU32, Ordering::Relaxed},
};

#[cfg(all(target_os = "espidf", feature = "panel-stats"))]
mod sdk;

#[derive(Default)]
struct Lane {
    calls: AtomicU32,
    pixels: AtomicU32,
    errors: AtomicU32,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Traffic {
    calls: u32,
    pixels: u32,
    errors: u32,
}

impl Lane {
    fn submitted(&self, result: i32, pixels: u32) {
        if result == 0 {
            self.calls.fetch_add(1, Relaxed);
            self.pixels.fetch_add(pixels, Relaxed);
        } else {
            self.errors.fetch_add(1, Relaxed);
        }
    }

    // Separate counters can straddle an interval. Their totals over a
    // sustained run measure submission traffic, not completed work.
    fn take(&self) -> Traffic {
        Traffic {
            calls: self.calls.swap(0, Relaxed),
            pixels: self.pixels.swap(0, Relaxed),
            errors: self.errors.swap(0, Relaxed),
        }
    }
}

#[derive(Default)]
struct Refreshes {
    frames: u32,
    bands: u32,
    pixels: u64,
    elapsed: u64,
    worst: u32,
    flush: u64,
    wait: u64,
    over_60hz: u32,
    over_30hz: u32,
}

#[derive(Default)]
struct DisplayStats(Mutex<Refreshes>);

impl DisplayStats {
    fn record(&self, bands: u32, pixels: u32, elapsed: u32, flush: u32, wait: u32) {
        if bands == 0 {
            return;
        }
        let mut total = self.0.lock().unwrap();
        total.frames += 1;
        total.bands += bands;
        total.pixels += u64::from(pixels);
        total.elapsed += u64::from(elapsed);
        total.worst = total.worst.max(elapsed);
        total.flush += u64::from(flush);
        total.wait += u64::from(wait);
        total.over_60hz += u32::from(elapsed > 1_000_000 / 60);
        total.over_30hz += u32::from(elapsed > 1_000_000 / 30);
    }

    fn take(&self) -> Refreshes {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_budget_counts_nonempty_refreshes_without_splitting_bands() {
        let stats = DisplayStats::default();
        stats.record(0, 0, 50_000, 10, 20);
        for us in [16_666, 16_667, 33_333, 33_334] {
            stats.record(2, 100, us, 10, 20);
        }
        let r = stats.take();
        assert_eq!((r.frames, r.bands, r.pixels), (4, 8, 400));
        assert_eq!((r.elapsed, r.worst), (100_000, 33_334));
        assert_eq!((r.flush, r.wait), (40, 80));
        assert_eq!((r.over_60hz, r.over_30hz), (3, 1));
        assert_eq!(stats.take().frames, 0);
    }

    #[test]
    fn rejected_submissions_do_not_inflate_traffic() {
        let lane = Lane::default();
        lane.submitted(0, 100);
        lane.submitted(-1, 300);
        lane.submitted(0, 40);
        assert_eq!(
            lane.take(),
            Traffic {
                calls: 2,
                pixels: 140,
                errors: 1
            }
        );
        assert_eq!(lane.take(), Traffic::default());
    }
}
