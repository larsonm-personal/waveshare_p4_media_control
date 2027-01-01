//! Android TV Remote v2 text input. Never read, store or reproduce the
//! existing text, selection offsets or label sent by the focused app.
use super::{IME, Message, Result, Status, Varint, packet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Focus {
    ime: Option<u32>,
    field: Option<u32>,
}

fn counter(message: Message<'_>) -> Result<Option<u32>> {
    let raw = message.number(1)?;
    Ok((1..=i32::MAX as u64).contains(&raw).then_some(raw as u32))
}

impl Focus {
    pub(super) fn from_app(message: Message<'_>) -> Result<Self> {
        Ok(Self {
            ime: counter(message.nested(1)?)?,
            field: counter(message.nested(2)?)?,
        })
    }

    pub(super) fn show(&mut self, message: Message<'_>) -> Result<()> {
        self.field = counter(message.nested(2)?)?;
        Ok(())
    }
}

/// One short, printable line. No key events, submission or command syntax.
pub fn valid_text(text: &str) -> bool {
    text.len() <= 96
        && !text.trim().is_empty()
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

impl Status<'_> {
    pub fn typing(&self) -> bool {
        self.on == Some(true)
            && self.features & IME != 0
            && !self.app.is_empty()
            && self.focus.ime.is_some()
            && self.focus.field.is_some()
    }

    /// One RemoteImeBatchEdit with one insertion. Use character counts
    /// for the cursor and UTF-8 byte counts for the protobuf lengths.
    pub fn insert(&self, text: &str, revision: u32, out: &mut [u8]) -> Result<Option<usize>> {
        if self.text_revision != revision || !self.typing() || !valid_text(text) {
            return Ok(None);
        }
        let cursor = text.chars().count() as u64;
        packet(out, Varint, |w| {
            w.group(21, |batch| {
                batch.number(1, u64::from(self.focus.ime.unwrap()))?;
                batch.number(2, u64::from(self.focus.field.unwrap()))?;
                batch.group(3, |edit| {
                    edit.number(1, 1)?;
                    edit.group(2, |field| {
                        field.number(1, cursor)?;
                        field.number(2, cursor)?;
                        field.bytes(3, text.as_bytes())
                    })
                })
            })
        })
        .map(Some)
    }
}
