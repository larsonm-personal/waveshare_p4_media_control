//! Version 1 OpenInfrared stream. Read each byte once, including skipped
//! profiles. Publish no candidate until the entire pack passes validation.
use super::{Candidate, Error, Hit, Query, Report};
use Error::InvalidIndex as Invalid;
use alloc::{string::String, vec::Vec};
use ir_records::{MAX_DURATION_US, MAX_PULSE_US, MAX_TIMINGS, MIN_TIMINGS};

pub const REVISION: &str = "31929ce275a9addc79d13ef3ca559974ff89e4ec";
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_RESULTS: usize = 24;
const MAX_LABELS: usize = 16;
const MAX_NAMES_BYTES: usize = 8192;

struct Stream<F> {
    read: F,
    remaining: usize,
    crc: crc32fast::Hasher,
    buffer: [u8; 4096],
    pos: usize,
    end: usize,
}

impl<F: FnMut(&mut [u8]) -> Result<(), Error>> Stream<F> {
    fn take(&mut self, length: usize) -> Result<&[u8], Error> {
        if self.end - self.pos < length {
            self.buffer.copy_within(self.pos..self.end, 0);
            self.end -= self.pos;
            self.pos = 0;
            let n = self.remaining.min(self.buffer.len() - self.end);
            if self.end + n < length {
                return Err(Invalid);
            }
            let chunk = &mut self.buffer[self.end..self.end + n];
            (self.read)(chunk)?;
            self.crc.update(chunk);
            self.remaining -= n;
            self.end += n;
        }
        let start = self.pos;
        self.pos += length;
        Ok(&self.buffer[start..self.pos])
    }

    fn short(&mut self) -> Result<usize, Error> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()) as usize)
    }

    fn word(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn name(&mut self, max: usize) -> Result<&str, Error> {
        let n = self.short()?;
        if n > max {
            return Err(Invalid);
        }
        let raw = self.take(n)?;
        if raw.iter().any(u8::is_ascii_control) || (n > 0 && raw.iter().all(|&b| b == b' ')) {
            return Err(Invalid);
        }
        core::str::from_utf8(raw).map_err(|_| Invalid)
    }

    // Magnitudes alternate mark/space, starting and ending with a mark.
    // A long space cannot be squeezed into a 16-bit timing.
    fn score(&mut self, query: &Query<'_>, selected: bool) -> Result<[Option<u32>; 2], Error> {
        let length = self.short()?;
        if !(MIN_TIMINGS..=MAX_TIMINGS).contains(&length) || length.is_multiple_of(2) {
            return Err(Invalid);
        }
        let mut errors = query
            .pairs
            .each_ref()
            .map(|p| (selected && length == p.frames[0].len()).then_some(0u32));
        let mut total = 0;
        for i in 0..length {
            let mut pulse = self.short()? as u32;
            if pulse == 0 {
                pulse = self.word()?;
                if pulse <= u16::MAX as u32 {
                    return Err(Invalid);
                }
            }
            if pulse > MAX_PULSE_US {
                return Err(Invalid);
            }
            total += pulse;
            for (error, pair) in errors.iter_mut().zip(&query.pairs) {
                if let Some(worst) = *error {
                    let [a, b] = pair.frames;
                    let current = pulse
                        .abs_diff(a[i].unsigned_abs())
                        .max(pulse.abs_diff(b[i].unsigned_abs()));
                    *error = (current <= pair.limit).then_some(worst.max(current));
                }
            }
        }
        if total > MAX_DURATION_US {
            return Err(Invalid);
        }
        Ok(errors)
    }

    fn scan(
        &mut self,
        query: &Query<'_>,
        contains: &str,
        vocabulary: &[&str],
    ) -> Result<Report, Error> {
        let count = self.word()?;
        if !(1..=8192).contains(&count) {
            return Err(Invalid);
        }
        let mut report = Report::default();
        let mut kept_bytes = 0;
        for _ in 0..count {
            let path = self.name(512)?;
            if path.is_empty() {
                return Err(Invalid);
            }
            let selected = contains.is_empty()
                || path
                    .as_bytes()
                    .windows(contains.len())
                    .any(|part| part.eq_ignore_ascii_case(contains.as_bytes()));
            // Save the name across buffer refills. Allocate only for a hit.
            let mut name = [0; 512];
            let profile = &mut name[..path.len()];
            if selected {
                report.searched += 1;
                profile.copy_from_slice(path.as_bytes());
            }
            let mut known = 0;
            let mut hits: [Option<Hit>; 2] = [None, None];
            for _ in 0..self.short()? {
                let errors = self.score(query, selected)?;
                let aliases = self.short()?;
                if aliases == 0 {
                    return Err(Invalid);
                }
                // Non-overlapping tolerances allow at most one button per frame.
                let mut collect = None;
                for (hit, error) in hits.iter_mut().zip(errors) {
                    let Some(error_us) = error else { continue };
                    if hit.as_ref().is_some_and(|h| h.error_us < error_us) {
                        continue;
                    }
                    if hit.as_ref().is_none_or(|h| h.error_us > error_us) {
                        *hit = Some(Hit {
                            error_us,
                            groups: Vec::new(),
                        });
                    }
                    let groups = &mut hit.as_mut().unwrap().groups;
                    if aliases + groups.iter().map(Vec::len).sum::<usize>() > MAX_LABELS {
                        return Err(Error::TooBroad);
                    }
                    groups.push(Vec::with_capacity(aliases));
                    collect = groups.last_mut();
                }
                for _ in 0..aliases {
                    let name = self.name(256)?;
                    if selected
                        && !name.is_empty()
                        && let Some(k) =
                            vocabulary.iter().position(|v| v.eq_ignore_ascii_case(name))
                    {
                        known |= 1 << k;
                    }
                    if let Some(group) = &mut collect {
                        group.push(String::from(name));
                    }
                }
            }
            for (n, hit) in report.profiles.iter_mut().zip(&hits) {
                *n += usize::from(hit.is_some());
            }
            if let [Some(a), Some(b)] = hits {
                let buttons = [a, b];
                kept_bytes += profile.len()
                    + buttons
                        .iter()
                        .flat_map(|h| &h.groups)
                        .flatten()
                        .map(String::len)
                        .sum::<usize>();
                if kept_bytes > MAX_NAMES_BYTES || report.matches.len() == MAX_RESULTS {
                    return Err(Error::TooBroad);
                }
                let candidate = Candidate {
                    profile: String::from(core::str::from_utf8(profile).map_err(|_| Invalid)?),
                    buttons,
                    known,
                };
                let rank = report
                    .matches
                    .partition_point(|m| m.worst_us() <= candidate.worst_us());
                report.matches.insert(rank, candidate);
            }
        }
        Ok(report)
    }
}

impl Query<'_> {
    /// Supply the exact file size and a forward reader that fills every
    /// requested slice or returns Unavailable. Use an empty filter for all
    /// families. Optional picker IDs are label positions (0..31).
    /// Match whole labels ignoring ASCII case and keep the original aliases.
    pub fn search(
        &self,
        size: usize,
        mut read: impl FnMut(&mut [u8]) -> Result<(), Error>,
        contains: &str,
        vocabulary: &[&str],
    ) -> Result<Report, Error> {
        if size == 0 {
            return Err(Error::Unavailable);
        }
        if !(68..=MAX_BYTES).contains(&size) {
            return Err(Invalid);
        }
        if vocabulary.len() > 32 {
            return Err(Error::TooBroad);
        }
        let mut header = [0; 64];
        read(&mut header)?;
        if &header[..8] != b"OIRRAW01"
            || &header[8..48] != REVISION.as_bytes()
            || &header[48..56] != b"GPL-2.0\0"
            || u32::from_le_bytes(header[56..60].try_into().unwrap()) as usize != size - 64
        {
            return Err(Invalid);
        }
        let checksum = u32::from_le_bytes(header[60..].try_into().unwrap());
        let mut stream = Stream {
            read,
            remaining: size - 64,
            crc: crc32fast::Hasher::new(),
            buffer: [0; 4096],
            pos: 0,
            end: 0,
        };
        let report = stream.scan(self, contains, vocabulary)?;
        if stream.remaining != 0 || stream.pos != stream.end || stream.crc.finalize() != checksum {
            return Err(Invalid);
        }
        Ok(report)
    }
}
