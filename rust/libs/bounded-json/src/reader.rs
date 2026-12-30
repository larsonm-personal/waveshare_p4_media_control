use crate::{Error, Kind, MAX_DEPTH, Options, Problem, Slot, Value};
use Problem::*;

/// Validate one complete document. The returned value borrows only the
/// scratch buffers. One byte per input byte and one slot per input byte
/// are conservative bounds. Smaller scratch buffers fail explicitly.
pub fn parse<'a>(
    input: &[u8],
    data: &'a mut [u8],
    slots: &'a mut [Slot],
    options: Options,
) -> Result<Value<'a>, Error> {
    Scratch { data, slots }
        .parse(input, options)
        .map(|(value, _)| value)
}

/// Caller-owned storage for one or more simultaneously borrowed documents.
pub struct Scratch<'a> {
    pub data: &'a mut [u8],
    pub slots: &'a mut [Slot],
}

impl<'a> Scratch<'a> {
    /// Decode one complete input and return exclusive use of the unused
    /// suffixes. A later parse cannot modify an earlier value. An error
    /// consumes this scratch but leaves earlier values intact.
    pub fn parse(self, input: &[u8], options: Options) -> Result<(Value<'a>, Self), Error> {
        let Self { data, slots } = self;
        if options.max_depth > MAX_DEPTH {
            return Err(Error {
                at: 0,
                problem: Depth,
            });
        }
        if input.len() >= u32::MAX as usize {
            return Err(Error {
                at: 0,
                problem: TooLong,
            });
        }
        core::str::from_utf8(input).map_err(|e| Error {
            at: e.valid_up_to(),
            problem: Encoding,
        })?;
        if let Some(at) = input.iter().position(|b| *b == 0) {
            return Err(Error {
                at,
                problem: Syntax,
            });
        }
        let mut r = Reader {
            input,
            data,
            slots,
            pos: if input.starts_with(b"\xef\xbb\xbf") {
                3
            } else {
                0
            },
            options,
            bytes: 0,
            n: 0,
        };
        r.tree()?;
        let (decoded, data) = r.data.split_at_mut(r.bytes);
        let (index, slots) = r.slots.split_at_mut(r.n);
        Ok((
            Value {
                data: decoded,
                slots: index,
                index: 0,
            },
            Self { data, slots },
        ))
    }
}

struct Reader<'s, 'a> {
    input: &'s [u8],
    data: &'a mut [u8],
    slots: &'a mut [Slot],
    pos: usize,
    bytes: usize,
    n: usize,
    options: Options,
}

impl Reader<'_, '_> {
    fn error(&self, problem: Problem) -> Error {
        Error {
            at: self.pos,
            problem,
        }
    }
    fn peek(&self) -> u8 {
        self.input.get(self.pos).copied().unwrap_or(0)
    }
    fn consume(&mut self, b: u8) -> bool {
        if self.peek() == b {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, b: u8) -> Result<(), Error> {
        if self.consume(b) {
            Ok(())
        } else {
            Err(self.error(Syntax))
        }
    }
    fn space(&mut self) -> Result<(), Error> {
        loop {
            while matches!(self.peek(), b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            }
            if !self.options.comments || !self.consume(b'/') {
                return Ok(());
            }
            if self.consume(b'/') {
                while !matches!(self.peek(), 0 | b'\n' | b'\r') {
                    self.pos += 1
                }
            } else if self.consume(b'*') {
                loop {
                    if self.peek() == 0 {
                        return Err(self.error(Syntax));
                    }
                    if self.input[self.pos..].starts_with(b"*/") {
                        self.pos += 2;
                        break;
                    }
                    self.pos += 1;
                }
            } else {
                return Err(self.error(Syntax));
            }
        }
    }
    fn push(&mut self, kind: Kind, start: usize) -> Result<usize, Error> {
        if self.n == self.slots.len() {
            return Err(self.error(NeedSlots));
        }
        let i = self.n;
        self.n += 1;
        self.slots[i] = [
            kind as u32,
            start as u32,
            (self.bytes - start) as u32,
            self.n as u32,
        ];
        Ok(i)
    }
    fn put(&mut self, value: &[u8]) -> Result<(), Error> {
        if value.len() > self.data.len() - self.bytes {
            return Err(self.error(NeedBytes));
        }
        let end = self.bytes + value.len();
        self.data[self.bytes..end].copy_from_slice(value);
        self.bytes = end;
        Ok(())
    }
    fn hex(&mut self) -> Result<u32, Error> {
        let mut n = 0;
        for _ in 0..4 {
            n = (n << 4)
                | (self.peek() as char)
                    .to_digit(16)
                    .ok_or_else(|| self.error(Syntax))?;
            self.pos += 1;
        }
        Ok(n)
    }
    fn escape(&mut self) -> Result<(), Error> {
        let code = self.peek();
        if code == 0 {
            return Err(self.error(Syntax));
        }
        self.pos += 1;
        let b = match code {
            b'\\' | b'"' | b'/' => code,
            b'n' => 10,
            b't' => 9,
            b'r' => 13,
            b'f' => 12,
            b'b' => 8,
            b'u' => {
                let mut cp = self.hex()?;
                if (0xd800..=0xdbff).contains(&cp) {
                    self.expect(b'\\')?;
                    self.expect(b'u')?;
                    let low = self.hex()?;
                    if !(0xdc00..=0xdfff).contains(&low) {
                        return Err(self.error(Encoding));
                    }
                    cp = 0x10000 + ((cp - 0xd800) << 10) + (low - 0xdc00);
                }
                let ch = char::from_u32(cp).ok_or_else(|| self.error(Encoding))?;
                return self.put(ch.encode_utf8(&mut [0u8; 4]).as_bytes());
            }
            _ => return Err(self.error(Syntax)),
        };
        self.put(&[b])
    }
    fn string(&mut self) -> Result<usize, Error> {
        self.expect(b'"')?;
        let start = self.bytes;
        loop {
            let from = self.pos;
            while !matches!(self.peek(), 0..=31 | b'"' | b'\\') {
                self.pos += 1;
            }
            self.put(&self.input[from..self.pos])?;
            if self.consume(b'"') {
                return self.push(Kind::String, start);
            }
            self.expect(b'\\')?;
            self.escape()?;
        }
    }
    fn unique(&self, object: usize, key: usize) -> bool {
        let name = |i: usize| {
            let [_, start, len, _] = self.slots[i];
            &self.data[start as usize..start as usize + len as usize]
        };
        let find = name(key);
        let mut i = object + 1;
        while i < key {
            if name(i) == find {
                return false;
            }
            i = self.slots[i + 1][3] as usize;
        }
        true
    }
    fn digits(&mut self) -> Result<(), Error> {
        let start = self.pos;
        while self.peek().is_ascii_digit() {
            self.pos += 1;
        }
        if start == self.pos {
            return Err(self.error(Number));
        }
        Ok(())
    }
    fn number(&mut self) -> Result<(), Error> {
        let start = self.pos;
        self.consume(b'-');
        if !self.consume(b'0') {
            self.digits()?;
        }
        if self.consume(b'.') {
            self.digits()?;
        }
        let exponent = self.consume(b'e') || self.consume(b'E');
        if exponent {
            if !self.consume(b'-') {
                self.consume(b'+');
            }
            self.digits()?;
        }
        let bytes = &self.input[start..self.pos];
        if (exponent || bytes.len() > 308)
            && !core::str::from_utf8(bytes)
                .ok()
                .and_then(|s| s.parse::<f64>().ok())
                .is_some_and(f64::is_finite)
        {
            return Err(self.error(Number));
        }
        self.put(bytes)
    }
    fn literal(&mut self, name: &[u8], kind: Kind) -> Result<(), Error> {
        if !self.input[self.pos..].starts_with(name) {
            return Err(self.error(Syntax));
        }
        self.pos += name.len();
        self.push(kind, self.bytes)?;
        Ok(())
    }
    fn tree(&mut self) -> Result<(), Error> {
        // Iterative even on a 32-bit target. The stack is fixed regardless
        // of the declared file size and child counts.
        let mut parents = [0usize; MAX_DEPTH + 1];
        let mut depth = 0;
        loop {
            self.space()?;
            if depth != 0 {
                let parent = parents[depth - 1];
                let object = self.slots[parent][0] == Kind::Object as u32;
                if self.consume(if object { b'}' } else { b']' }) {
                    self.slots[parent][3] = self.n as u32;
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    continue;
                }
                if depth > self.options.max_depth {
                    return Err(self.error(Depth));
                }
                if self.slots[parent][2] != 0 {
                    self.expect(b',')?;
                    self.space()?;
                }
                if object {
                    let at = self.pos;
                    let key = self.string()?;
                    if !self.unique(parent, key) {
                        return Err(Error {
                            at,
                            problem: Duplicate,
                        });
                    }
                    self.space()?;
                    self.expect(b':')?;
                    self.space()?;
                }
                self.slots[parent][2] += 1;
            }
            match self.peek() {
                b'{' | b'[' => {
                    let kind = if self.peek() == b'{' {
                        Kind::Object
                    } else {
                        Kind::Array
                    };
                    self.pos += 1;
                    parents[depth] = self.push(kind, self.bytes)?;
                    depth += 1;
                }
                b'"' => {
                    self.string()?;
                }
                b'n' => self.literal(b"null", Kind::Null)?,
                b't' => self.literal(b"true", Kind::True)?,
                b'f' => self.literal(b"false", Kind::False)?,
                b'-' | b'0'..=b'9' => {
                    let offset = self.bytes;
                    self.number()?;
                    self.push(Kind::Number, offset)?;
                }
                _ => return Err(self.error(Syntax)),
            }
            if depth == 0 {
                break;
            }
        }
        self.space()?;
        if self.pos != self.input.len() {
            return Err(self.error(Syntax));
        }
        Ok(())
    }
}
