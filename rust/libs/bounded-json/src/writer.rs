use crate::{Kind, MAX_DEPTH, Value};
use core::fmt::{self, Write};

/// Write a string including quotes. Ordinary UTF-8 is copied in spans.
pub fn quoted(out: &mut impl Write, text: &str) -> fmt::Result {
    out.write_char('"')?;
    let mut start = 0;
    for (pos, &b) in text.as_bytes().iter().enumerate() {
        if !(b < 32 || b == b'"' || b == b'\\') {
            continue;
        }
        out.write_str(&text[start..pos])?;
        match b {
            b'"' => out.write_str("\\\"")?,
            b'\\' => out.write_str("\\\\")?,
            8 => out.write_str("\\b")?,
            12 => out.write_str("\\f")?,
            b'\n' => out.write_str("\\n")?,
            b'\r' => out.write_str("\\r")?,
            b'\t' => out.write_str("\\t")?,
            _ => write!(out, "\\u{b:04x}")?,
        }
        start = pos + 1;
    }
    out.write_str(&text[start..])?;
    out.write_char('"')
}

fn line(out: &mut impl Write, pretty: bool, depth: usize) -> fmt::Result {
    if pretty {
        out.write_char('\n')?;
        out.write_str(
            &"                                                                "[..2 * depth],
        )?;
    }
    Ok(())
}

impl Value<'_> {
    /// Serialize only this subtree. Preserve insertion order and original
    /// numeric spelling. Pretty output uses two spaces. Comments and the
    /// optional input BOM are not data. Errors from the sink propagate.
    /// Discard partial output on error.
    pub fn write_json(self, out: &mut impl Write, pretty: bool) -> fmt::Result {
        // A nonempty container at the depth limit would need another
        // level for its children and has already been rejected.
        let mut parents = [0usize; MAX_DEPTH];
        let mut depth = 0;
        let mut current = self;
        loop {
            let start = current.index;
            let open = match current.kind() {
                Kind::Null => {
                    out.write_str("null")?;
                    false
                }
                Kind::True => {
                    out.write_str("true")?;
                    false
                }
                Kind::False => {
                    out.write_str("false")?;
                    false
                }
                Kind::Number => {
                    out.write_str(current.number().ok_or(fmt::Error)?)?;
                    false
                }
                Kind::String => {
                    quoted(out, current.text().ok_or(fmt::Error)?)?;
                    false
                }
                Kind::Array if current.count() == 0 => {
                    out.write_str("[]")?;
                    false
                }
                Kind::Object if current.count() == 0 => {
                    out.write_str("{}")?;
                    false
                }
                Kind::Array => {
                    out.write_char('[')?;
                    true
                }
                Kind::Object => {
                    out.write_char('{')?;
                    true
                }
            };
            current.index += 1;
            if open {
                parents[depth] = start;
                depth += 1;
            } else {
                loop {
                    if depth == 0 {
                        return Ok(());
                    }
                    let parent = Self {
                        index: parents[depth - 1],
                        ..self
                    };
                    if current.index != parent.after() {
                        out.write_char(',')?;
                        break;
                    }
                    depth -= 1;
                    line(out, pretty, depth)?;
                    out.write_char(if parent.kind() == Kind::Object {
                        '}'
                    } else {
                        ']'
                    })?;
                }
            }
            line(out, pretty, depth)?;
            let parent = Self {
                index: parents[depth - 1],
                ..self
            };
            if parent.kind() == Kind::Object {
                quoted(out, current.text().ok_or(fmt::Error)?)?;
                out.write_str(if pretty { ": " } else { ":" })?;
                current.index += 1;
            }
        }
    }
}
