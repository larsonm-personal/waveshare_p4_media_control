//! Compile one bounded GATT descriptor at connection time. Notification
//! handling updates only the bit sets for fields in the selected map.
use hidparser::{ArrayField, Report, ReportField, parse_report_descriptor};
use std::ops::Range;

#[derive(Clone, Copy)]
pub(super) enum Family {
    Keyboard,
    Consumer,
}
impl Family {
    fn application(self) -> u32 {
        match self {
            Self::Keyboard => 0x10006,
            Self::Consumer => 0xc0001,
        }
    }
    fn slot(self, usage: u32) -> Option<usize> {
        match self {
            Self::Keyboard => (0x70000..=0x700ff)
                .contains(&usage)
                .then_some((usage & 255) as usize),
            Self::Consumer if usage >> 16 == 12 => match usage as u16 {
                media_keys::PLAY_PAUSE => Some(0),
                media_keys::NEXT => Some(1),
                media_keys::PREVIOUS => Some(2),
                _ => None,
            },
            _ => None,
        }
    }
    // Array positions are logical values. Unused ranges still consume values.
    fn array(self, field: &ArrayField) -> Option<Vec<(u32, usize)>> {
        let wanted = match self {
            Self::Keyboard => 0x70000..=0x700ff,
            Self::Consumer => 0xc00b5..=0xc00cd,
        };
        let mut keys = Vec::new();
        let mut base = i64::from(i32::from(field.logical_minimum));
        for range in &field.usage_list {
            let first = range.start();
            let last = range.end();
            if last < first || last - first > 65535 {
                return None;
            }
            for usage in first.max(*wanted.start())..=last.min(*wanted.end()) {
                let Some(slot) = self.slot(usage) else {
                    continue;
                };
                if let Ok(value) = u32::try_from(base + i64::from(usage - first)) {
                    keys.push((value, slot));
                }
            }
            base += i64::from(last - first) + 1;
        }
        Some(keys)
    }
}

type Pressed = [u64; 4];
struct Field {
    bits: Range<u32>,
    selector: Selector,
}
enum Selector {
    Button(usize),
    Array(Vec<(u32, usize)>),
}
impl Field {
    fn read(&self, data: &[u8]) -> Option<usize> {
        let mut value = 0;
        for (shift, bit) in self.bits.clone().enumerate() {
            value |= u32::from(data[(bit / 8) as usize] >> (bit % 8) & 1) << shift;
        }
        match &self.selector {
            Selector::Button(slot) => (value != 0).then_some(*slot),
            Selector::Array(map) => map.iter().find(|(v, _)| *v == value).map(|&(_, slot)| slot),
        }
    }
}
struct Map {
    id: u8,
    awaiting_keyboard_report: bool,
    size: usize,
    fields: Vec<Field>,
    pressed: Pressed,
}

/// Put a bound on descriptor expansion before the library materializes
/// individual input, output and feature fields. GATT values max out at 512
/// octets. Zero-sized fields, long items and mismatched stacks are invalid.
fn bounded(mut data: &[u8]) -> Option<()> {
    let mut count = 0usize;
    let mut size = 0usize;
    let mut total = 0usize;
    let mut globals = Vec::new();
    let mut depth = 0usize;
    if data.len() > 4096 {
        return None;
    }
    while let Some((&tag, rest)) = data.split_first() {
        if tag == 0xfe {
            return None;
        }
        let n = [0, 1, 2, 4][usize::from(tag & 3)];
        let mut bytes = [0; 4];
        bytes[..n].copy_from_slice(rest.get(..n)?);
        data = &rest[n..];
        let v = u32::from_le_bytes(bytes) as usize;
        match tag & 0xfc {
            0x74 => size = v,
            0x94 => count = v,
            0xa4 => {
                if globals.len() == 16 {
                    return None;
                }
                globals.push((count, size));
            }
            0xb4 => (count, size) = globals.pop()?,
            0xa0 => {
                depth += 1;
                if depth > 16 {
                    return None;
                }
            }
            0xc0 => depth = depth.checked_sub(1)?,
            0x80 | 0x90 | 0xb0 => {
                if size == 0 || count == 0 || size.checked_mul(count)? > 4096 {
                    return None;
                }
                total = total.checked_add(count)?;
                if total > 4096 {
                    return None;
                }
            }
            _ => {}
        }
    }
    (depth == 0 && globals.is_empty() && total > 0).then_some(())
}

pub(super) fn reports(descriptor: &[u8]) -> Option<Vec<Report>> {
    bounded(descriptor)?;
    let parsed = parse_report_descriptor(descriptor).ok()?;
    if parsed.input_reports.is_empty() || !parsed.bad_input_reports.is_empty() {
        return None;
    }
    Some(parsed.input_reports)
}

#[derive(Default)]
pub(super) struct Decoder {
    maps: Vec<Map>,
}

impl Decoder {
    pub(super) fn ready(&self) -> bool {
        !self.maps.is_empty()
    }

    pub(super) fn new(family: Family, descriptor: &[u8]) -> Option<Self> {
        let mut maps = Vec::new();
        for report in reports(descriptor)? {
            let id = u8::try_from(report.report_id.map_or(0, u32::from)).ok()?;
            let size = report.size_in_bits.div_ceil(8);
            if size == 0 || size > 512 {
                return None;
            }
            let mut fields = Vec::new();
            for field in report.fields {
                let (bits, selector) = match field {
                    ReportField::Variable(f)
                        if !f.attributes.relative
                            && !f.attributes.constant
                            && f.application_collection()
                                .is_some_and(|c| u32::from(c.usage) == family.application()) =>
                    {
                        let Some(slot) = family.slot(f.usage.into()) else {
                            continue;
                        };
                        (f.bits, Selector::Button(slot))
                    }
                    ReportField::Array(f)
                        if !f.attributes.relative
                            && !f.attributes.constant
                            && f.application_collection()
                                .is_some_and(|c| u32::from(c.usage) == family.application()) =>
                    {
                        let keys = family.array(&f)?;
                        if keys.is_empty() {
                            continue;
                        }
                        (f.bits, Selector::Array(keys))
                    }
                    _ => continue,
                };
                if bits.end as usize > size * 8 || bits.is_empty() || bits.len() > 32 {
                    return None;
                }
                fields.push(Field { bits, selector });
            }
            if !fields.is_empty() {
                maps.push(Map {
                    id,
                    awaiting_keyboard_report: matches!(family, Family::Keyboard),
                    size,
                    fields,
                    pressed: [0; 4],
                });
            }
        }
        (!maps.is_empty()).then_some(Self { maps })
    }
    pub(super) fn input(&mut self, id: u8, data: &[u8]) -> Option<Pressed> {
        let map = self
            .maps
            .iter_mut()
            .find(|m| m.id == id && m.size == data.len())?;
        map.awaiting_keyboard_report = false;
        map.pressed = [0; 4];
        for f in &map.fields {
            if let Some(slot) = f.read(data) {
                map.pressed[slot / 64] |= 1 << (slot % 64);
            }
        }
        let mut pressed = [0; 4];
        for map in &self.maps {
            // An unseen keyboard report may still hold a pairing key.
            // Keep the other reports' bits, but never signal a partial idle.
            if map.awaiting_keyboard_report {
                return None;
            }
            for (out, value) in pressed.iter_mut().zip(map.pressed) {
                *out |= value;
            }
        }
        Some(pressed)
    }
}
