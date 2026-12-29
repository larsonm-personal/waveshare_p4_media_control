//! Review the bounded RMT2 table first. The native owner inflates one
//! record at a time and supplies identity and digest facts for a second
//! check. No compressed payload, drawing or storage handle crosses here.
use super::{Failure, Kind, ResultDoc, Value, Writer, content::ROLES};
use crate::bindings;

pub const HEADER: usize = 24;
pub const BANK: usize = 128 * 1024;
pub const MAP: usize = 64 * 1024;
pub const DRAWING: usize = 128 * 1024;
const _: () = assert!(ROLES.len() == 4);

fn word(h: &[u8; HEADER], p: usize) -> usize {
    u32::from_le_bytes([h[p], h[p + 1], h[p + 2], h[p + 3]]) as usize
}
fn count(v: Option<Value<'_>>, max: usize) -> Option<usize> {
    let n = usize::try_from(v?.integer()?).ok()?;
    (n > 0 && n <= max).then_some(n)
}

impl Writer<'_> {
    fn asset_table(&mut self, header: &[u8; HEADER], bytes: usize, emit: bool) -> ResultDoc<u32> {
        if &header[4..8] != b"RMT2"
            || !(HEADER..=BANK).contains(&bytes)
            || word(header, 0) != bytes - 4
        {
            return Err(self.invalid(format_args!("Invalid remote bank size or header")));
        }
        if self.buf.len() < (if emit { 32 } else { 16 }) {
            return Err(Failure::Capacity);
        }
        let mut mask = 0;
        let mut offset = HEADER;
        for (i, role) in ROLES.iter().enumerate() {
            let length = word(header, 8 + i * 4);
            if length > bytes - offset || (length != 0 && length <= 4) {
                return Err(self.invalid(format_args!("Incomplete handset: {role}")));
            }
            if length != 0 {
                mask |= 1 << i
            }
            if emit {
                for value in [offset, length] {
                    self.buf[self.used..self.used + 4]
                        .copy_from_slice(&(value as u32).to_ne_bytes());
                    self.used += 4;
                }
            }
            offset += length;
        }
        if offset != bytes {
            return Err(self.invalid(format_args!("Trailing handset data")));
        }
        Ok(mask)
    }

    fn review_asset(&mut self, role: &str, selected: Value<'_>, record: Value<'_>) -> ResultDoc {
        self.fields(selected, &["profile", "revision"])?;
        self.fields(
            record,
            &[
                "id",
                "device",
                "revision",
                "width",
                "height",
                "buttons",
                "map_bytes",
                "svg_bytes",
                "digest",
                "drawing",
            ],
        )?;
        let id = record.get("id").and_then(Value::text).unwrap_or("");
        if record.get("device").and_then(Value::text) != Some(role)
            || !bindings::identifier(id)
            || selected.get("profile").and_then(Value::text) != Some(id)
            || count(record.get("revision"), 65535).is_none()
            || count(record.get("revision"), 65535) != count(selected.get("revision"), 65535)
        {
            return Err(self.invalid(format_args!("Wrong handset or revision for {role}")));
        }
        for (key, limit) in [
            ("width", 8192),
            ("height", 8192),
            ("buttons", 128),
            ("map_bytes", MAP),
            ("svg_bytes", DRAWING),
        ] {
            if count(record.get(key), limit).is_none() {
                return Err(self.invalid(format_args!("Invalid handset {key} for {role}")));
            }
        }
        let digest = record.get("digest").and_then(Value::text).unwrap_or("");
        if digest.len() != 64
            || !digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || record.get("drawing").and_then(Value::text) != Some(digest)
        {
            return Err(self.invalid(format_args!("Drawing mismatch for {role}")));
        }
        Ok(())
    }

    pub fn assets(
        &mut self,
        doc: Value<'_>,
        header: &[u8; HEADER],
        layout_only: bool,
        generation: u64,
    ) -> ResultDoc {
        self.used = 0;
        if layout_only {
            self.asset_table(header, count(Some(doc), BANK).unwrap_or(0), true)?;
            return Ok(());
        }
        self.fields(doc, &["size", "selected", "records"])?;
        let bytes = count(doc.get("size"), BANK).unwrap_or(0);
        let mask = self.asset_table(header, bytes, false)?;
        let mut table = |name| {
            doc.get(name)
                .filter(|v| v.kind() == Kind::Object)
                .ok_or_else(|| self.invalid(format_args!("Missing handset {name}")))
        };
        let selected = table("selected")?;
        let records = table("records")?;
        self.fields(selected, ROLES)?;
        self.fields(records, ROLES)?;
        for (i, role) in ROLES.iter().enumerate() {
            match (selected.get(role), records.get(role), mask & (1 << i) != 0) {
                (None, None, false) => {}
                (Some(choice), Some(record), true) => self.review_asset(role, choice, record)?,
                _ => return Err(self.invalid(format_args!("Wrong bank slot for {role}"))),
            }
        }
        let next = generation
            .checked_add(1)
            .ok_or_else(|| self.invalid(format_args!("Asset generation exhausted")))?;
        self.buf[..8].copy_from_slice(&next.to_ne_bytes());
        self.buf[8..12].copy_from_slice(&mask.to_ne_bytes());
        self.buf[12..16].copy_from_slice(&(bytes as u32).to_ne_bytes());
        self.used = 16;
        Ok(())
    }
}
