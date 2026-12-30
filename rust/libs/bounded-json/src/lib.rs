#![no_std]
#![forbid(unsafe_code)]
//! A bounded, read-only JSON tree for caller-supplied storage. JSONC is
//! opt-in. Object keys are unique after escape decoding. Offsets are bytes
//! in the original UTF-8 input, including an optional leading BOM.
mod reader;
mod writer;
pub use reader::{Scratch, parse};
pub use writer::quoted;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Problem {
    Encoding,
    Syntax,
    Duplicate,
    Depth,
    Number,
    NeedSlots,
    NeedBytes,
    TooLong,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Error {
    pub at: usize,
    pub problem: Problem,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub comments: bool,
    /// The depth of a root value is zero. A value at the limit may
    /// still be an empty array or object.
    pub max_depth: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            comments: false,
            max_depth: 16,
        }
    }
}

pub const MAX_DEPTH: usize = 32;

/// Scratch words for one key, scalar or container. All bit patterns are
/// valid, so the owner can lend ordinary word-aligned memory. Scratch
/// contents are unspecified after an error. No input data is modified.
pub type Slot = [u32; 4];

/// A safe allocation bound for a valid JSON or JSONC input. A non-root
/// key or value always follows an opener, comma or colon. Punctuation
/// inside strings and comments can only overestimate the count. Also
/// cap the bound using the shortest encodings, nested arrays of one digit.
pub fn slot_capacity(input: &[u8]) -> usize {
    let separators = input
        .iter()
        .filter(|c| matches!(c, b'[' | b'{' | b',' | b':'))
        .count();
    1 + separators.min(input.len() / 2)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Null,
    False,
    True,
    Number,
    String,
    Array,
    Object,
}

/// Read one scratch record after a successful parse. Useful for streaming
/// a flat index to a foreign caller without another tree or recursion.
/// For strings and numbers (first, second) is the decoded byte range as
/// (start, length). For containers second counts children or key/value
/// pairs. The last word skips the subtree. Only use the root's records().
pub fn record([kind, first, second, after]: Slot) -> Option<(Kind, u32, u32, u32)> {
    let tag = match kind {
        0 => Kind::Null,
        1 => Kind::False,
        2 => Kind::True,
        3 => Kind::Number,
        4 => Kind::String,
        5 => Kind::Array,
        6 => Kind::Object,
        _ => return None,
    };
    Some((tag, first, second, after))
}

/// A borrowed subtree. Cloning copies only its view.
#[derive(Clone, Copy, Debug)]
pub struct Value<'a> {
    data: &'a [u8],
    slots: &'a [Slot],
    index: usize,
}

impl<'a> Value<'a> {
    fn slot(self) -> Slot {
        self.slots[self.index]
    }
    fn after(self) -> usize {
        self.slot()[3] as usize
    }
    pub fn kind(self) -> Kind {
        record(self.slot()).map_or(Kind::Null, |item| item.0)
    }
    /// Number of array elements or object members. Scalar sizes are zero.
    pub fn count(self) -> usize {
        if matches!(self.kind(), Kind::Array | Kind::Object) {
            self.slot()[2] as usize
        } else {
            0
        }
    }
    /// Size of the subtree in scratch records, including keys and root.
    pub fn records(self) -> usize {
        self.after() - self.index
    }
    pub fn as_bool(self) -> Option<bool> {
        match self.kind() {
            Kind::True => Some(true),
            Kind::False => Some(false),
            _ => None,
        }
    }
    fn raw(self) -> Option<&'a str> {
        let [_, start, len, _] = self.slot();
        core::str::from_utf8(&self.data[start as usize..start as usize + len as usize]).ok()
    }
    pub fn text(self) -> Option<&'a str> {
        if self.kind() == Kind::String {
            self.raw()
        } else {
            None
        }
    }
    /// Preserve the source numeric spelling to distinguish 1, 1.0 and 1e0.
    pub fn number(self) -> Option<&'a str> {
        if self.kind() == Kind::Number {
            self.raw()
        } else {
            None
        }
    }
    pub fn integer(self) -> Option<i64> {
        self.number()?.parse().ok()
    }
    pub fn real(self) -> Option<f64> {
        self.number()?.parse().ok()
    }
    fn children(self, kind: Kind) -> Children<'a> {
        let next = Self {
            index: self.index + 1,
            ..self
        };
        let end = if self.kind() == kind {
            self.after()
        } else {
            self.index + 1
        };
        Children { next, end }
    }
    /// Empty for non-arrays. Check `kind()` when a specific shape is required.
    pub fn elements(self) -> impl Iterator<Item = Self> + Clone {
        self.children(Kind::Array)
    }
    pub fn members(self) -> impl Iterator<Item = (&'a str, Self)> + Clone {
        let mut children = self.children(Kind::Object);
        core::iter::from_fn(move || Some((children.next()?.text()?, children.next()?)))
    }
    pub fn get(self, key: &str) -> Option<Self> {
        self.members().find(|(k, _)| *k == key).map(|(_, v)| v)
    }
    pub fn at(self, index: usize) -> Option<Self> {
        self.elements().nth(index)
    }
}

#[derive(Clone)]
struct Children<'a> {
    next: Value<'a>,
    end: usize,
}
impl<'a> Iterator for Children<'a> {
    type Item = Value<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.next.index >= self.end {
            return None;
        }
        let value = self.next;
        self.next.index = value.after();
        Some(value)
    }
}
