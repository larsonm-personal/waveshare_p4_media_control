//! Shared trace format for desktop playback and read-only receiver capture.
use crate::prelude::*;
use media_clients::denon::{Input, Power, Reading};

#[derive(Default)]
pub struct Recorder {
    aliases: BTreeMap<String, String>,
}
impl Recorder {
    pub fn line(
        &mut self,
        reading: Option<&Reading>,
        started: u64,
        at: u64,
        combined: bool,
    ) -> String {
        let mut event = json!({"at_ms":at,"read_ms":at.saturating_sub(started)});
        if combined {
            event.set("combined", true);
        }
        if let Some(reading) = reading {
            let z = &reading.zone;
            let mut input = &z.input;
            if !input.is_empty() && Input::named(input).is_none() {
                let n = self.aliases.len() + 1;
                input = self
                    .aliases
                    .entry(input.clone())
                    .or_insert_with(|| format!("Input {n}"));
            }
            event["zone"] = json!({"on":z.power==Power::On,"input":input,"db":z.db,"muted":z.muted,"mode":z.mode});
            if let Some(s) = &reading.signal
                && z.view().can_read_signal()
            {
                event["signal"] = super::signal_fields(s);
            }
        } else {
            event.set("unavailable", true);
        }
        event.to_string()
    }
}
