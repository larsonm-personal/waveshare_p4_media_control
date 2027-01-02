//! Opt-in physical display trial. LVGL publishes a whole non-empty
//! refresh at a time. PPA and DMA submit on other tasks and must never
//! block on the reporting thread.
use std::sync::{
    Mutex,
    atomic::{AtomicU32, Ordering::Relaxed},
};

#[cfg(all(target_os = "espidf", feature = "panel-stats"))]
mod sdk;
#[cfg(all(target_os = "espidf", feature = "panel-stats"))]
pub(crate) use sdk::{DisplaySpan, contact, publish};
mod latency;

// Wall and idle microseconds come from the same core at each boundary.
// A missed sample invalidates both adjacent windows. Never bridge a gap.
fn cpu_time(before: Option<[u64; 2]>, after: Option<[u64; 2]>) -> Option<(u64, u64)> {
    let [start, idle_start] = before?;
    let [end, idle_end] = after?;
    let elapsed = end.checked_sub(start)?;
    let idle = idle_end.checked_sub(idle_start)?;
    let busy = elapsed.checked_sub(idle)?;
    (elapsed > 0).then_some((busy, elapsed))
}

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

// Worker completions can straddle the refresh and reporting boundaries.
// A counter per core keeps the dispatcher independent of the frame lock.
#[derive(Default)]
struct Draws([AtomicU32; 2]);

impl Draws {
    fn record(&self, core: u32) {
        self.0[core as usize].fetch_add(1, Relaxed);
    }

    fn take(&self) -> [u32; 2] {
        self.0.each_ref().map(|count| count.swap(0, Relaxed))
    }
}

#[derive(Default)]
struct Refreshes {
    manager: [u32; 2],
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

// Enough for five seconds at 100 Hz. Never grow a sample buffer on the
// display task. Counters still cover the entire interval if it runs long.
const CAPACITY: usize = 512;

struct Window {
    total: Refreshes,
    times: Vec<u32>,
}

impl Window {
    fn new() -> Option<Self> {
        let mut times = Vec::new();
        times.try_reserve_exact(CAPACITY).ok()?;
        Some(Self {
            total: Refreshes::default(),
            times,
        })
    }

    // Called after the buffer swap, with no display lock held.
    fn distribution(&mut self) -> Distribution {
        distribution(&mut self.times, self.total.frames)
    }
}

fn distribution(times: &mut [u32], count: u32) -> Distribution {
    let n = times.len();
    if n == 0 || n != count as usize {
        return Distribution(None);
    }
    times.sort_unstable();
    let median = times[(n - 1) / 2].midpoint(times[n / 2]);
    Distribution(Some((median, times[(n * 95).div_ceil(100) - 1])))
}

struct Distribution(Option<(u32, u32)>);

impl std::fmt::Display for Distribution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Some((median, p95)) => write!(f, "median={median} p95={p95}"),
            None => f.write_str("median=- p95=-"),
        }
    }
}

struct DisplayStats(Mutex<Window>);

impl DisplayStats {
    fn record(
        &self,
        bands: u32,
        pixels: u32,
        elapsed: u32,
        flush: u32,
        wait: u32,
        manager_core: u32,
    ) {
        if bands == 0 {
            return;
        }
        let mut window = self.0.lock().unwrap();
        if window.times.len() < CAPACITY {
            window.times.push(elapsed);
        }
        let total = &mut window.total;
        total.frames += 1;
        // Refreshes outside the adapter task count towards frames only.
        if let Some(count) = total.manager.get_mut(manager_core as usize) {
            *count += 1;
        }
        total.bands += bands;
        total.pixels += u64::from(pixels);
        total.elapsed += u64::from(elapsed);
        total.worst = total.worst.max(elapsed);
        total.flush += u64::from(flush);
        total.wait += u64::from(wait);
        total.over_60hz += u32::from(elapsed > 1_000_000 / 60);
        total.over_30hz += u32::from(elapsed > 1_000_000 / 30);
    }

    fn take(&self, spare: &mut Window) {
        spare.times.clear();
        spare.total = Refreshes::default();
        std::mem::swap(&mut *self.0.lock().unwrap(), spare);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_time_uses_each_cores_own_window_and_rejects_incomplete_intervals() {
        let start = u64::from(u32::MAX) - 1;
        let before = Some([start, start - 5]);
        let after = Some([start + 10, start + 2]);
        assert_eq!(cpu_time(before, after), Some((3, 10)));
        assert_eq!(
            cpu_time(before, Some([start + 10, start + 5])),
            Some((0, 10))
        );
        assert_eq!(
            cpu_time(before, Some([start + 10, start - 5])),
            Some((10, 10))
        );
        assert_eq!(cpu_time(None, after), None);
        assert_eq!(cpu_time(before, None), None);
        assert_eq!(cpu_time(before, before), None);
        assert_eq!(cpu_time(after, before), None);
        assert_eq!(cpu_time(before, Some([start + 10, start + 6])), None);
        assert_eq!(cpu_time(before, Some([start + 10, start - 6])), None);
    }

    #[test]
    fn frame_budget_counts_nonempty_refreshes_without_splitting_bands() {
        let stats = DisplayStats(Mutex::new(Window::new().unwrap()));
        let mut window = Window::new().unwrap();
        stats.record(0, 0, 50_000, 10, 20, 0);
        for us in [16_666, 16_667, 33_333, 33_334] {
            stats.record(2, 100, us, 10, 20, 0);
        }
        stats.take(&mut window);
        let r = &window.total;
        assert_eq!((r.frames, r.bands, r.pixels), (4, 8, 400));
        assert_eq!((r.elapsed, r.worst), (100_000, 33_334));
        assert_eq!((r.flush, r.wait), (40, 80));
        assert_eq!((r.over_60hz, r.over_30hz), (3, 1));
        assert_eq!(window.distribution().to_string(), "median=25000 p95=33334");
        stats.take(&mut window);
        assert_eq!(window.total.frames, 0);
        assert_eq!(window.distribution().to_string(), "median=- p95=-");
    }

    #[test]
    fn orders_only_the_finished_window_and_reuses_both_buffers() {
        let stats = DisplayStats(Mutex::new(Window::new().unwrap()));
        let mut window = Window::new().unwrap();
        let spare = window.times.as_ptr();
        for us in (1..=20).rev() {
            stats.record(2, 100, us, 0, 0, 0);
        }
        stats.take(&mut window);
        stats.record(1, 10, u32::MAX, 0, 0, 0);
        assert_eq!(window.distribution().0, Some((10, 19)));
        stats.take(&mut window);
        assert_eq!(window.times.as_ptr(), spare);
        assert_eq!(window.distribution().0, Some((u32::MAX, u32::MAX)));
    }

    #[test]
    fn never_presents_a_prefix_as_the_whole_distribution() {
        let stats = DisplayStats(Mutex::new(Window::new().unwrap()));
        let mut window = Window::new().unwrap();
        for count in [CAPACITY, CAPACITY + 1, 1] {
            for us in 1..=count {
                stats.record(1, 1, us as u32, 0, 0, 0);
            }
            stats.take(&mut window);
            assert_eq!(window.total.frames as usize, count);
            assert_eq!(window.total.worst as usize, count);
            assert_eq!(window.times.len(), count.min(CAPACITY));
            assert_eq!(window.distribution().0.is_some(), count <= CAPACITY);
        }
    }

    #[test]
    fn separates_manager_refreshes_from_worker_completions_on_both_cores() {
        let stats = DisplayStats(Mutex::new(Window::new().unwrap()));
        let mut window = Window::new().unwrap();
        let draws = Draws::default();
        for core in [1, 0, 1, u32::MAX] {
            stats.record(1, 1, 100, 0, 0, core);
        }
        stats.record(0, 0, 100, 0, 0, 0);
        for core in [0, 1, 0, 0, 0] {
            draws.record(core);
        }
        stats.take(&mut window);
        assert_eq!(window.total.frames, 4);
        assert_eq!(window.total.manager, [1, 2]);
        assert_eq!(draws.take(), [4, 1]);
        stats.take(&mut window);
        assert_eq!(window.total.manager, [0, 0]);
        assert_eq!(draws.take(), [0, 0]);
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
