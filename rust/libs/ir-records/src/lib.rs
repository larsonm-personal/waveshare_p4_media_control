//! Bounded, borrowed IR observations. No allocation, matching, or device access.
#![no_std]
#![forbid(unsafe_code)]

use core::num::NonZeroU32;

pub const MIN_TIMINGS: usize = 3;
/// Includes the optional terminal space.
pub const MAX_TIMINGS: usize = 7168;
pub const MAX_PULSE_US: u32 = 100_000;
pub const MAX_DURATION_US: u32 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Count,
    Incomplete,
    Pulse,
    Duration,
    Gap,
    Carrier,
    Identity,
    Duplicate,
    PossibleRepeat,
    Catalog,
}

/// A complete observation. Debug output deliberately omits pulse data.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Waveform<'a> {
    timings: &'a [i32],
    terminal_idle: Option<u32>,
    duration: u32,
}

impl core::fmt::Debug for Waveform<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Waveform")
            .field("count", &self.timings.len())
            .field("duration_us", &self.duration)
            .finish_non_exhaustive()
    }
}

impl<'a> Waveform<'a> {
    /// Validate before trimming. A truncated mark cannot become a valid
    /// shorter recording by mistaking the previous space for terminal idle.
    pub fn new(raw: &'a [i32], reported_len: usize) -> Result<Self, Error> {
        if !(MIN_TIMINGS..=MAX_TIMINGS).contains(&reported_len) {
            return Err(Error::Count);
        }
        if raw.len() != reported_len {
            return Err(Error::Incomplete);
        }
        let mut duration = 0;
        for (i, &pulse) in raw.iter().enumerate() {
            let us = pulse.unsigned_abs();
            if us == 0 || us > MAX_PULSE_US || (pulse > 0) != (i % 2 == 0) {
                return Err(Error::Pulse);
            }
            // Only a final negative space is idle. Internal gaps count.
            if pulse > 0 || i + 1 < raw.len() {
                duration += us;
                if duration > MAX_DURATION_US {
                    return Err(Error::Duration);
                }
            }
        }
        let idle = (raw.len() % 2 == 0).then(|| raw[raw.len() - 1].unsigned_abs());
        Ok(Self {
            timings: &raw[..raw.len() - usize::from(idle.is_some())],
            terminal_idle: idle,
            duration,
        })
    }

    pub fn timings_us(self) -> &'a [i32] {
        self.timings
    }
    pub fn terminal_idle_us(self) -> Option<u32> {
        self.terminal_idle
    }
    pub fn duration_us(self) -> u32 {
        self.duration
    }

    /// A threshold is an explicit interpretation, never a change to the
    /// observation. Preserve later short fragments for inspection.
    pub fn segments(self, gap_us: Option<u32>) -> Result<impl Iterator<Item = Segment<'a>>, Error> {
        if matches!(gap_us, Some(0)) {
            return Err(Error::Gap);
        }
        let split = move |t: &i32| *t < 0 && gap_us.is_some_and(|gap| t.unsigned_abs() >= gap);
        if split(&self.timings[1]) {
            return Err(Error::Gap);
        }
        let mut rest = self.timings;
        Ok(core::iter::from_fn(move || {
            if rest.is_empty() {
                return None;
            }
            let end = rest.iter().position(&split).unwrap_or(rest.len());
            let (timings_us, tail) = rest.split_at(end);
            let gap_after_us = tail.first().map(|t| t.unsigned_abs());
            rest = tail.get(1..).unwrap_or_default();
            Some(Segment {
                timings_us,
                gap_after_us,
            })
        }))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Segment<'a> {
    pub timings_us: &'a [i32],
    pub gap_after_us: Option<u32>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Hertz(u32);

impl Hertz {
    pub fn new(hz: u32) -> Result<Self, Error> {
        if !(20_000..=60_000).contains(&hz) {
            return Err(Error::Carrier);
        }
        Ok(Self(hz))
    }

    pub fn get(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Carrier {
    Unknown,
    Assumed(Hertz),
    Measured(Hertz),
    /// A published value is not a measurement of a local handset.
    Declared(Hertz),
}

/// Scope comparisons to one receiver. Boot zero is valid, sequence zero is not.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CaptureId {
    boot: u32,
    sequence: NonZeroU32,
}

impl CaptureId {
    pub fn new(boot: u32, sequence: u32) -> Result<Self, Error> {
        if boot > i32::MAX as u32 || sequence > i32::MAX as u32 {
            return Err(Error::Identity);
        }
        Ok(Self {
            boot,
            sequence: NonZeroU32::new(sequence).ok_or(Error::Identity)?,
        })
    }
    pub fn parts(self) -> (u32, u32) {
        (self.boot, self.sequence.get())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeat {
    Unknown,
    NotFlagged,
    Possible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capture<'a> {
    pub waveform: Waveform<'a>,
    pub carrier: Carrier,
    pub id: Option<CaptureId>,
    pub repeat: Repeat,
}

impl Capture<'_> {
    /// Only a known, distinct ID can count towards a set of independent presses.
    /// A missing repeat hint is still unknown after this check.
    pub fn distinct_id(&self, previous: &[CaptureId]) -> Result<CaptureId, Error> {
        if self.repeat == Repeat::Possible {
            return Err(Error::PossibleRepeat);
        }
        let id = self.id.ok_or(Error::Identity)?;
        if previous.contains(&id) {
            return Err(Error::Duplicate);
        }
        Ok(id)
    }
}

/// An exact key in one pinned OpenInfrared revision. Keep each alias as
/// its own reference, even if it has exactly the same waveform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogRef<'a> {
    revision: &'a str,
    profile: &'a str,
    key: &'a str,
}

impl<'a> CatalogRef<'a> {
    pub fn new(revision: &'a str, profile: &'a str, key: &'a str) -> Result<Self, Error> {
        fn valid(s: &str, max: usize) -> bool {
            s.len() <= max
                && !s.trim_matches(' ').is_empty()
                && !s.bytes().any(|b| b.is_ascii_control())
        }
        if revision.len() != 40
            || !revision
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !valid(profile, 512)
            || !valid(key, 256)
        {
            return Err(Error::Catalog);
        }
        Ok(Self {
            revision,
            profile,
            key,
        })
    }
    pub fn revision(self) -> &'a str {
        self.revision
    }
    pub fn profile(self) -> &'a str {
        self.profile
    }
    pub fn key(self) -> &'a str {
        self.key
    }
}

/// A learned button retains the original press. Matching it does not turn
/// it into a catalog import or erase other candidate references.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button<'a> {
    Learned(Capture<'a>),
    Catalog {
        source: CatalogRef<'a>,
        waveform: Waveform<'a>,
        carrier: Hertz,
    },
}

impl<'a> Button<'a> {
    pub fn waveform(self) -> Waveform<'a> {
        match self {
            Self::Learned(c) => c.waveform,
            Self::Catalog { waveform, .. } => waveform,
        }
    }
    pub fn carrier(self) -> Carrier {
        match self {
            Self::Learned(c) => c.carrier,
            Self::Catalog { carrier, .. } => Carrier::Declared(carrier),
        }
    }
}
