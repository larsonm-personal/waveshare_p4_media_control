//! Resolve the public initial scene, equipment goals and page references.
//! Protocol-specific input aliases and value conversions stay in Denon.
use super::{AUDIO, Failure, Kind, PLAYERS, POWER, ResultDoc, Value, Writer};
use crate::bindings;

fn token(list: &[&str], field: Option<Value<'_>>) -> Option<u32> {
    let s = field?.text()?;
    list.iter().position(|&v| v == s).map(|n| n as u32)
}

impl Writer<'_> {
    fn linked_buttons(&mut self, doc: Value<'_>) -> ResultDoc {
        let rows = doc.get("buttons");
        let Some(rows) = rows else { return Ok(()) };
        if rows.kind() != Kind::Array {
            return Err(self.invalid(format_args!("Expected button references")));
        }
        for entry in rows.elements() {
            let mut fields = entry.elements().map(Value::text);
            let (Some(Some(path)), Some(Some(kind)), Some(Some(target)), None) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                return Err(self.invalid(format_args!("Invalid button reference")));
            };
            let (set, why) = match kind {
                "light" => ("lighting", "Unknown lighting scene"),
                "switch" => ("outlets", "Unknown or protected switch"),
                _ => return Err(self.invalid(format_args!("Invalid button reference"))),
            };
            if !doc.get(set).is_some_and(|v| {
                v.kind() == Kind::Array
                    && v.elements().any(|id| {
                        if kind == "light" {
                            id.text() == Some(target)
                        } else {
                            let mut role = id.elements();
                            id.kind() == Kind::Array
                                && id.count() == 2
                                && role.next().and_then(Value::text) == Some(target)
                                && role.next().is_some_and(|v| v.kind() == Kind::False)
                        }
                    })
            }) {
                return Err(self.invalid(format_args!("{why} at {path}.target")));
            }
        }
        Ok(())
    }
    fn audio_mask(&mut self, values: Value<'_>, i: usize) -> ResultDoc<u32> {
        if values.kind() != Kind::Object {
            return Err(self.invalid(format_args!("Expected an object at scenes[{i}].audio")));
        }
        let mut mask = 0;
        for (k, option) in AUDIO.iter().enumerate() {
            if let Some(v) = values.get(option) {
                if v.text().is_none() {
                    return Err(self.invalid(format_args!("Invalid scenes[{i}].audio.{option}")));
                }
                mask |= 1u32 << k;
            }
        }
        if values.count() != mask.count_ones() as usize {
            return Err(self.invalid(format_args!("Unknown setting in scenes[{i}].audio")));
        }
        Ok(mask)
    }
    fn goal_row(&mut self, item: Value<'_>, i: usize) -> ResultDoc<[u32; 4]> {
        let receiver = token(POWER, item.get("receiver"))
            .ok_or_else(|| self.invalid(format_args!("Invalid scenes[{i}].receiver")))?;
        let tv = token(POWER, item.get("tv"))
            .ok_or_else(|| self.invalid(format_args!("Invalid scenes[{i}].tv")))?;
        if let Some(input) = item.get("input")
            && !input
                .text()
                .is_some_and(|s| s.len() <= 64 && bindings::caption(s))
        {
            return Err(self.invalid(format_args!("Invalid scenes[{i}].input")));
        }
        let player = token(PLAYERS, item.get("playback"))
            .ok_or_else(|| self.invalid(format_args!("Invalid scenes[{i}].playback")))?;
        let audio = match item.get("audio") {
            None => 0,
            Some(obj) => self.audio_mask(obj, i)?,
        };
        if POWER[receiver as usize] != "on" && (item.get("input").is_some() || audio != 0) {
            return Err(self.invalid(format_args!(
                "scenes[{i}].receiver must be on for input or audio settings"
            )));
        }
        Ok([receiver, tv, player, audio])
    }
    pub(super) fn scene_targets(&mut self, doc: Value<'_>) -> ResultDoc {
        self.fields(
            doc,
            &["scenes", "initial", "buttons", "outlets", "lighting"],
        )?;
        self.linked_buttons(doc)?;
        let Some(list) = doc
            .get("scenes")
            .filter(|s| s.kind() == Kind::Array && (1..=4).contains(&s.count()))
        else {
            return Err(self.invalid(format_args!("Expected one to four scenes.")));
        };
        let current = match doc.get("initial") {
            None => 1,
            Some(v) if v.text() == Some("off") => 0,
            Some(v) => v
                .text()
                .and_then(|s| {
                    list.elements()
                        .position(|item| item.get("id").and_then(Value::text) == Some(s))
                })
                .map(|i| i + 1)
                .ok_or_else(|| {
                    self.invalid(format_args!(
                        "Unknown scene ID. Use off or an ID from scenes."
                    ))
                })?,
        };
        let bytes = list.count() * 20;
        if self.buf.len() < bytes {
            return Err(Failure::Capacity);
        }
        for (i, item) in list.elements().enumerate() {
            let [receiver, tv, playback, options] = self.goal_row(item, i)?;
            for n in [receiver, tv, playback, options, u32::from(current == i + 1)] {
                self.buf[self.used..self.used + 4].copy_from_slice(&n.to_ne_bytes());
                self.used += 4;
            }
        }
        Ok(())
    }
}
