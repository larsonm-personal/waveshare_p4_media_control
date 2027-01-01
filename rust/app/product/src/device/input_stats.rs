//! Falling edges before the room combines opposite turns or coalesces PWR.
//! Only the physical panel trial pays for this buffer and the ISR clock read.
use std::fmt;
use std::sync::atomic::{
    AtomicU32,
    Ordering::{Acquire, Relaxed, Release},
};

const CAPACITY: u32 = 512;
const TIME_MASK: u32 = (1 << 30) - 1;

#[cfg(target_os = "espidf")]
pub(crate) static EDGES: Edges = Edges::new();

pub(crate) struct Edges {
    samples: [AtomicU32; CAPACITY as usize],
    written: AtomicU32,
    read: AtomicU32,
    dropped: AtomicU32,
}

impl Edges {
    const fn new() -> Self {
        Self {
            samples: [const { AtomicU32::new(0) }; CAPACITY as usize],
            written: AtomicU32::new(0),
            read: AtomicU32::new(0),
            dropped: AtomicU32::new(0),
        }
    }

    // The single GPIO ISR service dispatches all three pins serially.
    // Publish only after writing the sample. Never wait for DrawStats.
    pub(crate) fn record(&self, step: i32, micros: u32) {
        let pos = self.written.load(Relaxed);
        if pos.wrapping_sub(self.read.load(Acquire)) >= CAPACITY {
            self.dropped.fetch_add(1, Relaxed);
            return;
        }
        let channel = match step {
            1 => 0,
            -1 => 1,
            _ => 2,
        };
        self.samples[(pos % CAPACITY) as usize]
            .store((channel << 30) | (micros & TIME_MASK), Relaxed);
        self.written.store(pos.wrapping_add(1), Release);
    }
}

#[derive(Default)]
pub(crate) struct Reporter {
    previous: [Option<u32>; 3],
}

#[derive(Default)]
struct Channel {
    count: u32,
    close: u32,
    min_us: Option<u32>,
}

#[derive(Default)]
pub(crate) struct Window {
    channels: [Channel; 3],
    dropped: u32,
}

impl Reporter {
    pub(crate) fn drain(&mut self, edges: &Edges) -> Option<Window> {
        let mut window = Window::default();
        let mut pos = edges.read.load(Relaxed);
        let end = edges.written.load(Acquire);
        while pos != end {
            let sample = edges.samples[(pos % CAPACITY) as usize].load(Relaxed);
            let index = (sample >> 30) as usize;
            let time = sample & TIME_MASK;
            let channel = &mut window.channels[index];
            channel.count += 1;
            if let Some(last) = self.previous[index].replace(time) {
                let gap = time.wrapping_sub(last) & TIME_MASK;
                channel.close += u32::from(gap < 2_000);
                channel.min_us = Some(channel.min_us.map_or(gap, |min| min.min(gap)));
            }
            pos = pos.wrapping_add(1);
        }
        window.dropped = edges.dropped.swap(0, Relaxed);
        edges.read.store(end, Release);
        // Bridge adjacent five-second reports only. An idle window breaks
        // the sequence well before the 30-bit microsecond clock wraps.
        for (last, channel) in self.previous.iter_mut().zip(&window.channels) {
            if channel.count == 0 || window.dropped != 0 {
                *last = None;
            }
        }
        (window.dropped != 0 || window.channels.iter().any(|c| c.count != 0)).then_some(window)
    }
}

impl fmt::Display for Window {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, c) in ["cw", "ccw", "pwr"].into_iter().zip(&self.channels) {
            write!(
                f,
                "{name}={} {name}_close={} {name}_min_us=",
                c.count, c.close
            )?;
            match c.min_us {
                Some(us) => write!(f, "{us} ")?,
                None => write!(f, "- ")?,
            }
        }
        write!(f, "dropped={}", self.dropped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposite_turns_and_repeated_power_survive_the_same_drain() {
        let edges = Edges::new();
        let mut reporter = Reporter::default();
        for (step, us) in [(1, 0), (-1, 50), (0, 70), (0, 70), (1, 1999), (-1, 2050)] {
            edges.record(step, us);
        }
        let window = reporter.drain(&edges).unwrap();
        assert_eq!(
            window.to_string(),
            "cw=2 cw_close=1 cw_min_us=1999 ccw=2 ccw_close=0 ccw_min_us=2000 pwr=2 pwr_close=1 pwr_min_us=0 dropped=0"
        );
        assert!(reporter.drain(&edges).is_none());
    }

    #[test]
    fn gap_crosses_report_and_clock_wrap_but_not_idle() {
        let edges = Edges::new();
        let mut reporter = Reporter::default();
        edges.record(1, TIME_MASK - 10);
        assert_eq!(reporter.drain(&edges).unwrap().channels[0].min_us, None);
        edges.record(1, 9);
        assert_eq!(reporter.drain(&edges).unwrap().channels[0].min_us, Some(20));
        edges.record(-1, 20);
        reporter.drain(&edges).unwrap();
        edges.record(1, 30);
        assert_eq!(reporter.drain(&edges).unwrap().channels[0].min_us, None);
    }

    #[test]
    fn full_ring_reports_loss_and_recovers_after_index_wrap() {
        let edges = Edges::new();
        edges.written.store(u32::MAX, Relaxed);
        edges.read.store(u32::MAX, Relaxed);
        let mut reporter = Reporter::default();
        for us in 0..CAPACITY + 3 {
            edges.record(-1, us);
        }
        let window = reporter.drain(&edges).unwrap();
        assert_eq!(window.channels[1].count, CAPACITY);
        assert_eq!(window.dropped, 3);
        edges.record(-1, 600);
        let next = reporter.drain(&edges).unwrap();
        assert_eq!(next.channels[1].min_us, None);
        assert_eq!(next.channels[1].count, 1);
        assert_eq!(next.dropped, 0);
    }
}
