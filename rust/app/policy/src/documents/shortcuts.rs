use super::{Kind, ResultDoc, USAGES, Value, Writer};

// Usage, modifier and key order are stable keyboard positions. Shift is
// optional. Ctrl and Alt always select different bindings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Trigger {
    pub usage: u8,
    pub ctrl: bool,
    pub shift: bool,
}

impl Writer<'_> {
    fn trigger(&mut self, item: Value<'_>, i: usize) -> ResultDoc<Trigger> {
        let (Some(key), Some(mods), Some(_)) =
            (item.get("key"), item.get("mods"), item.get("bind"))
        else {
            return Err(self.invalid(format_args!(
                "Expected mods, key and bind at pages.shortcuts[{i}]"
            )));
        };
        if item.count() != 3 {
            return Err(self.invalid(format_args!(
                "Expected mods, key and bind at pages.shortcuts[{i}]"
            )));
        }
        let key = key.text().ok_or_else(|| {
            self.invalid(format_args!(
                "Expected a key name at pages.shortcuts[{i}].key"
            ))
        })?;
        let pos = USAGES
            .iter()
            .position(|s| key.eq_ignore_ascii_case(s))
            .ok_or_else(|| {
                self.invalid(format_args!(
                    "Unknown keyboard key at pages.shortcuts[{i}].key"
                ))
            })?;
        if mods.kind() != Kind::Array {
            return Err(self.invalid(format_args!(
                "Expected a modifier list at pages.shortcuts[{i}].mods"
            )));
        }
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        for name in mods.elements() {
            let name = name.text().ok_or_else(|| {
                self.invalid(format_args!(
                    "Expected a key name at pages.shortcuts[{i}].mods"
                ))
            })?;
            if !ctrl && name.eq_ignore_ascii_case("ctrl") {
                ctrl = true;
            } else if !alt && name.eq_ignore_ascii_case("alt") {
                alt = true;
            } else if !shift && name.eq_ignore_ascii_case("shift") {
                shift = true;
            } else {
                return Err(self.invalid(format_args!(
                    "Unknown or repeated modifier at pages.shortcuts[{i}].mods"
                )));
            }
        }
        if ctrl == alt {
            return Err(self.invalid(format_args!(
                "Use either Ctrl or Alt with optional Shift at pages.shortcuts[{i}].mods"
            )));
        }
        Ok(Trigger {
            usage: 4 + pos as u8,
            ctrl,
            shift,
        })
    }

    pub(super) fn shortcuts(&mut self, items: Value<'_>) -> ResultDoc {
        if items.kind() != Kind::Array {
            return Err(self.invalid(format_args!("Expected an array at pages.shortcuts")));
        }
        let mut seen = [0u8; USAGES.len()];
        for (i, item) in items.elements().enumerate() {
            let key = self.trigger(item, i)?;
            let bit = 1 << (u8::from(key.ctrl) + 2 * u8::from(key.shift));
            let mask = &mut seen[usize::from(key.usage - 4)];
            if *mask & bit != 0 {
                let first = items
                    .elements()
                    .take(i)
                    .position(|value| self.trigger(value, 0) == Ok(key))
                    .unwrap_or(i);
                return Err(self.invalid(format_args!(
                    "Duplicate shortcut at pages.shortcuts[{first}] and pages.shortcuts[{i}]"
                )));
            }
            *mask |= bit;
            if self.buf.len() - self.used < 12 {
                self.used = 0;
                return Err(super::Failure::Capacity);
            }
            for word in [
                u32::from(key.usage),
                u32::from(key.ctrl),
                u32::from(key.shift),
            ] {
                self.buf[self.used..self.used + 4].copy_from_slice(&word.to_ne_bytes());
                self.used += 4;
            }
            if let Some(bind) = item.get("bind")
                && (bind.text() == Some("none")
                    || bind.get("ir").and_then(|ir| ir.get("timings_us")).is_some())
            {
                return Err(self.invalid(format_args!(
                    "Use a Home action or public catalog reference at pages.shortcuts[{i}].bind"
                )));
            }
        }
        Ok(())
    }
}
