//! Raw infrared matching only. No device access, protocol decoder or saved controls.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;
mod index;
pub mod learning;

use alloc::{string::String, vec::Vec};
pub use index::{MAX_BYTES, REVISION};
use ir_records::{Capture, Error as RecordError, Waveform};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Press(RecordError),
    LengthsDiffer,
    RepeatsDisagree,
    KeysTooSimilar,
    Unavailable,
    InvalidIndex,
    TooBroad,
}

#[derive(Clone, Copy, Default)]
pub struct Options {
    pub gap_us: Option<u32>,
    pub tolerance_us: Option<u32>,
}

struct Pair<'a> {
    frames: [&'a [i32]; 2],
    spread: u32,
    limit: u32,
}

fn difference(a: &[i32], b: &[i32]) -> u32 {
    debug_assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

impl<'a> Pair<'a> {
    fn new(a: Waveform<'a>, b: Waveform<'a>, options: Options) -> Result<Self, Error> {
        let first = |wave: Waveform<'a>| {
            let mut parts = wave.segments(options.gap_us).map_err(Error::Press)?;
            Ok(parts.next().expect("validated waveform").timings_us)
        };
        let frames = [first(a)?, first(b)?];
        if frames[0].len() != frames[1].len() {
            return Err(Error::LengthsDiffer);
        }
        let spread = difference(frames[0], frames[1]);
        let limit = options.tolerance_us.unwrap_or(spread);
        if spread > limit {
            return Err(Error::RepeatsDisagree);
        }
        Ok(Self {
            frames,
            spread,
            limit,
        })
    }
}

/// Borrow four separately numbered observations in A1, A2, B1, B2 order.
/// The session owner supplies captures from one receiver. No carrier assumption.
pub struct Query<'a> {
    pairs: [Pair<'a>; 2],
}

impl<'a> Query<'a> {
    pub fn new(presses: [Capture<'a>; 4], options: Options) -> Result<Self, Error> {
        let mut ids = [presses[0].distinct_id(&[]).map_err(Error::Press)?; 4];
        for i in 1..presses.len() {
            ids[i] = presses[i].distinct_id(&ids[..i]).map_err(Error::Press)?;
        }
        let [a1, a2, b1, b2] = presses.map(|p| p.waveform);
        let a = Pair::new(a1, a2, options)?;
        let b = Pair::new(b1, b2, options)?;
        if a.frames[0].len() == b.frames[0].len() {
            for x in a.frames {
                for y in b.frames {
                    if difference(x, y) <= a.limit.saturating_add(b.limit) {
                        return Err(Error::KeysTooSimilar);
                    }
                }
            }
        }
        Ok(Self { pairs: [a, b] })
    }

    pub fn spread_us(&self) -> [u32; 2] {
        self.pairs.each_ref().map(|p| p.spread)
    }

    pub fn tolerance_us(&self) -> [u32; 2] {
        self.pairs.each_ref().map(|p| p.limit)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Hit {
    pub error_us: u32,
    /// One group per equally close waveform. An empty label means unnamed.
    pub groups: Vec<Vec<String>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Candidate {
    pub profile: String,
    pub buttons: [Hit; 2],
    known: u32,
}

impl Candidate {
    pub fn worst_us(&self) -> u32 {
        self.buttons[0].error_us.max(self.buttons[1].error_us)
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub searched: usize,
    pub profiles: [usize; 2],
    pub matches: Vec<Candidate>,
}

impl Report {
    pub fn best_count(&self) -> usize {
        let Some(first) = self.matches.first() else {
            return 0;
        };
        self.matches
            .iter()
            .take_while(|m| m.worst_us() == first.worst_us())
            .count()
    }

    /// Filter only by explicitly recognized catalog labels. IDs are positions
    /// in the vocabulary passed to search. Set IDs index the ranked results.
    #[cfg(feature = "picker")]
    pub fn filter(&self, wanted: &[u8]) -> ir_picker::ButtonList {
        let sets = self.matches.iter().enumerate().map(|(i, m)| {
            let keys = (0..32).filter(|&k| m.known & (1u32 << k) != 0).collect();
            (i as u32, keys)
        });
        ir_picker::filter_buttons(sets, wanted)
    }
}
