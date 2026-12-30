//! The desktop pipes carry newline-delimited JSON. A delayed newline must
//! never renew stale evidence, so the timestamp is that of the first byte.
use serde::de::DeserializeOwned;

const MAX_LINE: usize = 256 * 1024;

#[derive(Default)]
pub(super) struct Reports {
    pending: Vec<u8>,
    start: u64,
    discard: bool,
}

impl Reports {
    /// Yield every complete line, including an explicit failure for a bad
    /// report. A consumer can revoke an earlier reading immediately.
    pub fn feed<T: DeserializeOwned>(
        &mut self,
        bytes: &[u8],
        now: u64,
    ) -> impl Iterator<Item = (u64, Option<T>)> {
        bytes
            .split_inclusive(|b| *b == b'\n')
            .filter_map(move |part| {
                if self.pending.is_empty() && !self.discard {
                    self.start = now;
                }
                self.discard |= part.len() > MAX_LINE - self.pending.len();
                if !part.ends_with(b"\n") {
                    if !self.discard {
                        self.pending.extend_from_slice(part);
                    }
                    return None;
                }

                let report = if self.discard {
                    None
                } else if self.pending.is_empty() {
                    serde_json::from_slice(part).ok()
                } else {
                    self.pending.extend_from_slice(part);
                    serde_json::from_slice(&self.pending).ok()
                };
                self.pending.clear();
                self.discard = false;
                Some((self.start, report))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_retain_independent_arrival_times() {
        let mut reports = Reports::default();
        assert_eq!(reports.feed::<u32>(b"1", 50).next(), None);
        assert_eq!(reports.feed::<u32>(b"", 60).next(), None);
        let packet = reports.feed::<u32>(b"8\n?\n24\n3", 100).collect::<Vec<_>>();
        assert_eq!(packet, [(50, Some(18)), (100, None), (100, Some(24))]);
        assert_eq!(
            reports.feed::<u32>(b"4\n", 200).next(),
            Some((100, Some(34)))
        );
    }

    #[test]
    fn too_long_drops_one_whole_line_then_recovers() {
        let mut reports = Reports::default();
        let spaces = vec![b' '; MAX_LINE - 2];
        assert_eq!(reports.feed::<u8>(&spaces, 0).next(), None);
        assert_eq!(reports.feed::<u8>(b"7\n", 1).next(), Some((0, Some(7))));
        assert_eq!(reports.feed::<u8>(&spaces, 2).next(), None);
        assert_eq!(reports.feed::<u8>(b"   ", 3).next(), None);
        let result = reports.feed::<u8>(b"1\n2\n", 4).collect::<Vec<_>>();
        assert_eq!(result, [(2, None), (4, Some(2))]);
        assert!(reports.pending.is_empty());
    }
}
