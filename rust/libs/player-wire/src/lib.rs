#![no_std]
#![forbid(unsafe_code)]
//! Bounded framing and packet handling for local network media players.
//! The caller owns the transport, byte buffers, clock and identity.

pub mod android;
pub mod cast;
pub mod disc;
pub mod heos;
pub mod webos;

/// Minimal read-only view of a parsed JSON document. Fields borrowed by a
/// result remain valid only while this document is alive. Non-arrays must
/// yield no items. Return the original decimal token for numbers.
pub trait Json<'a>: Copy {
    fn object(self) -> bool;
    fn array(self) -> bool;
    fn get(self, key: &str) -> Option<Self>;
    fn items(self) -> impl Iterator<Item = Self>;
    fn text(self) -> Option<&'a str>;
    fn number(self) -> Option<&'a str>;
    fn boolean(self) -> Option<bool>;
    fn string(self, key: &str) -> Option<&'a str> {
        self.get(key)?.text()
    }
    fn decimal(self, key: &str) -> Option<&'a str> {
        self.get(key)?.number()
    }
    fn only(self) -> Option<Self> {
        let mut items = self.items();
        let first = items.next()?;
        items.next().is_none().then_some(first)
    }
}

use core::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    TooLarge,
    NoSpace,
}
type Result<T> = core::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefix {
    Varint,
    Network32,
}

const LIMIT: usize = 65536;

/// Leave the source untouched if the prefix or payload is incomplete.
pub fn frame(input: &[u8], format: Prefix) -> Result<Option<Range<usize>>> {
    let (n, size) = match format {
        Prefix::Network32 => {
            let Some(&bytes) = input.first_chunk::<4>() else {
                return Ok(None);
            };
            let length = u32::from_be_bytes(bytes);
            if length == 0 {
                return Err(Error::Invalid);
            }
            (4, u64::from(length))
        }
        Prefix::Varint => {
            let Some(pair) = integer(input)? else {
                return Ok(None);
            };
            pair
        }
    };
    if size > LIMIT as u64 {
        return Err(Error::TooLarge);
    }
    let end = n + size as usize;
    Ok((end <= input.len()).then_some(n..end))
}

fn integer(input: &[u8]) -> Result<Option<(usize, u64)>> {
    let mut value = 0;
    for (i, &c) in input.iter().enumerate() {
        if i == 9 && c > 1 {
            return Err(Error::Invalid);
        }
        value |= u64::from(c & 127) << (i * 7);
        if c < 128 {
            return Ok(Some((i + 1, value)));
        }
    }
    Ok(None)
}

fn take<'a>(input: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (first, rest) = input.split_at_checked(n).ok_or(Error::Invalid)?;
    *input = rest;
    Ok(first)
}
fn read(input: &mut &[u8]) -> Result<u64> {
    let (n, v) = integer(input)?.ok_or(Error::Invalid)?;
    *input = &input[n..];
    Ok(v)
}

#[derive(Clone, Copy, Default)]
struct Field<'a> {
    value: u64,
    data: &'a [u8],
}

#[derive(Clone, Copy)]
struct Message<'a>(&'a [u8]);

impl<'a> Message<'a> {
    fn find(self, tag: u32) -> Result<Option<Field<'a>>> {
        let mut raw = self.0;
        while !raw.is_empty() {
            let id = u32::try_from(read(&mut raw)?).map_err(|_| Error::Invalid)?;
            if id >> 3 == 0 {
                return Err(Error::Invalid);
            }
            let mut f = Field::default();
            match id & 7 {
                0 => f.value = read(&mut raw)?,
                1 => f.data = take(&mut raw, 8)?,
                2 => {
                    let n = usize::try_from(read(&mut raw)?).map_err(|_| Error::Invalid)?;
                    f.data = take(&mut raw, n)?;
                }
                5 => f.data = take(&mut raw, 4)?,
                _ => return Err(Error::Invalid),
            }
            if id >> 3 == tag {
                return Ok(Some(f));
            }
        }
        Ok(None)
    }
    fn number(self, tag: u32) -> Result<u64> {
        Ok(self.find(tag)?.unwrap_or_default().value)
    }
    fn bytes(self, tag: u32) -> Result<&'a [u8]> {
        Ok(self.find(tag)?.unwrap_or_default().data)
    }
    fn nested(self, tag: u32) -> Result<Self> {
        self.bytes(tag).map(Self)
    }
}

struct Writer<'a> {
    output: &'a mut [u8],
    len: usize,
}

impl Writer<'_> {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        let end = self.len.checked_add(data.len()).ok_or(Error::TooLarge)?;
        self.output
            .get_mut(self.len..end)
            .ok_or(Error::NoSpace)?
            .copy_from_slice(data);
        self.len = end;
        Ok(())
    }
    fn int(&mut self, mut value: u64) -> Result<()> {
        while value >= 128 {
            self.write(&[(value as u8) | 128])?;
            value >>= 7;
        }
        self.write(&[value as u8])
    }
    fn number(&mut self, tag: u32, value: u64) -> Result<()> {
        self.int(u64::from(tag << 3))?;
        self.int(value)
    }
    fn bytes(&mut self, tag: u32, bytes: &[u8]) -> Result<()> {
        self.int(u64::from((tag << 3) | 2))?;
        self.int(bytes.len() as u64)?;
        self.write(bytes)
    }
    fn group(&mut self, tag: u32, f: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        self.int(u64::from((tag << 3) | 2))?;
        self.sized(Prefix::Varint, f)
    }
    fn sized(&mut self, format: Prefix, f: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let start = self.len;
        match format {
            Prefix::Network32 => self.write(&[0; 4])?,
            Prefix::Varint => self.write(&[0])?,
        }
        let first = self.len;
        f(self)?;
        let length = self.len - first;
        if length > LIMIT {
            return Err(Error::TooLarge);
        }
        if format == Prefix::Network32 {
            self.output[start..first].copy_from_slice(&(length as u32).to_be_bytes());
        } else {
            // The common nested fields all have a one-byte length.
            let extra = usize::from(length >= 128) + usize::from(length >= 16384);
            let end = self.len + extra;
            if end > self.output.len() {
                return Err(Error::NoSpace);
            }
            if extra > 0 {
                self.output.copy_within(first..self.len, first + extra);
            }
            self.len = start;
            self.int(length as u64)?;
            self.len = end;
        }
        Ok(())
    }
}

fn packet(
    out: &mut [u8],
    format: Prefix,
    f: impl FnOnce(&mut Writer<'_>) -> Result<()>,
) -> Result<usize> {
    let mut w = Writer {
        output: out,
        len: 0,
    };
    w.sized(format, f)?;
    Ok(w.len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_frames_advance_in_either_format() {
        for prefix in [Prefix::Varint, Prefix::Network32] {
            let mut raw = [0; 280];
            let n = packet(&mut raw, prefix, |w| w.write(&[7; 130])).unwrap();
            for end in 0..n {
                assert_eq!(frame(&raw[..end], prefix), Ok(None));
            }
            raw.copy_within(0..n, n);
            let r = frame(&raw[..n * 2], prefix).unwrap().unwrap();
            assert_eq!(r.end, n);
            assert_eq!(raw[r.clone()], [7; 130]);
            assert_eq!(frame(&raw[n..2 * n], prefix), Ok(Some(r)));
            assert_eq!(
                packet(&mut raw[..n - 1], prefix, |w| w.write(&[7; 130])),
                Err(Error::NoSpace)
            );
        }
    }

    #[test]
    fn reject_oversized_and_truncated_fields() {
        assert_eq!(
            frame(&65537u32.to_be_bytes(), Prefix::Network32),
            Err(Error::TooLarge)
        );
        assert_eq!(frame(&[0; 4], Prefix::Network32), Err(Error::Invalid));
        assert_eq!(frame(&[129, 128, 4], Prefix::Varint), Err(Error::TooLarge));
        assert_eq!(frame(&[128; 9], Prefix::Varint), Ok(None));
        assert_eq!(frame(&[255; 10], Prefix::Varint), Err(Error::Invalid));
        for data in [
            &[255; 10][..],
            &[26, 4, 1],
            &[0, 0],
            &[11],
            &[9, 0],
            &[29, 1],
        ] {
            assert!(Message(data).find(3).is_err());
        }
    }

    #[test]
    fn skip_other_wire_types_and_read_nested_fields() {
        let mut raw = [0; 80];
        let n = packet(&mut raw, Prefix::Varint, |w| {
            w.write(&[9, 0, 0, 0, 0, 0, 0, 0, 0, 21, 0, 0, 0, 0])?;
            w.number(7, 17)?;
            w.group(5, |w| w.bytes(1, b"news"))
        })
        .unwrap();
        let m = Message(&raw[1..n]);
        assert_eq!(m.number(7), Ok(17));
        assert_eq!(m.nested(5).unwrap().bytes(1).unwrap(), b"news");
        assert!(m.find(9).unwrap().is_none());
    }
}
