//! Body limits for the loopback Webmin client. The limit applies to both
//! the HTTP representation and the decoded UTF-8 result.
use crate::prelude::Result;
use flate2::read::GzDecoder;
use puck_profiles::Secret;
use std::io::Read;
use zeroize::Zeroize;

pub const LIMIT: usize = 128 * 1024;

#[derive(Default)]
pub enum Capture {
    /// The caller reads the stream directly after fetching its headers.
    #[default]
    Stream,
    Frame(Secret<Vec<u8>>),
    TooLarge,
}

impl Capture {
    pub fn frame() -> Self {
        Self::Frame(Secret::new(Vec::new()))
    }

    pub fn push(&mut self, chunk: &[u8]) {
        let Self::Frame(data) = self else { return };
        if chunk.len() > LIMIT - data.len() {
            *self = Self::TooLarge;
            return;
        }
        data.extend_from_slice(chunk);
    }

    pub fn finish(self, gzip: bool) -> Result<Secret<String>> {
        match self {
            Self::Frame(data) => decode(data, gzip),
            _ => Err("Invalid frame".into()),
        }
    }
}

pub fn decode(mut bytes: Secret<Vec<u8>>, gzip: bool) -> Result<Secret<String>> {
    if bytes.len() > LIMIT {
        return Err("Response too large".into());
    }
    if !gzip {
        return String::from_utf8(std::mem::take(&mut *bytes))
            .map(Secret::new)
            .map_err(|e| {
                e.into_bytes().zeroize();
                "Bad text".into()
            });
    }

    // Reading one extra byte distinguishes an exact fit from a truncated
    // response. Reading to EOF also lets the decoder validate the trailer.
    let mut text = Secret::new(String::new());
    GzDecoder::new(&bytes[..])
        .take((LIMIT + 1) as u64)
        .read_to_string(&mut text)
        .map_err(|_| "Bad gzip")?;
    if text.len() > LIMIT {
        return Err("Response too large".into());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;

    fn gzip(size: usize) -> Secret<Vec<u8>> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&vec![b'x'; size]).unwrap();
        Secret::new(encoder.finish().unwrap())
    }

    #[test]
    fn reject_partial_invalid_and_oversized_frames() {
        let mut stream = Capture::default();
        stream.push(b"read directly");
        assert!(matches!(stream, Capture::Stream));
        let mut exact = Capture::frame();
        exact.push(&vec![b'x'; LIMIT - 1]);
        exact.push(b"y");
        assert_eq!(exact.finish(false).unwrap().len(), LIMIT);
        let mut excess = Capture::frame();
        excess.push(&vec![b'x'; LIMIT]);
        excess.push(b"y");
        excess.push(b"would fit on its own");
        assert!(excess.finish(false).is_err());
        assert!(decode(Secret::new(vec![0xff]), false).is_err());
        assert!(decode(Secret::new(vec![b'x'; LIMIT + 1]), false).is_err());
    }

    #[test]
    fn a_gzip_prefix_is_never_a_complete_reply() {
        assert_eq!(decode(gzip(LIMIT), true).unwrap().len(), LIMIT);
        assert!(decode(gzip(LIMIT + 1), true).is_err());
        let mut truncated = gzip(16);
        truncated.pop();
        assert!(decode(truncated, true).is_err());
    }
}
