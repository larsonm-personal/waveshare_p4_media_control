//! Shared trace format for desktop playback and read-only receiver capture.
use avr_control::owned::Reading;
use avr_control::{Input, Power};
use json_values::{JsonExt, json};
use std::collections::BTreeMap;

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
        let mut event = json!({"at_ms": at, "read_ms": at.saturating_sub(started)});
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
            event["zone"] = json!({
                "on": z.power == Power::On,
                "input": input,
                "db": z.db,
                "muted": z.muted,
                "mode": z.mode,
            });
            if let Some(s) = &reading.signal
                && z.view().can_read_signal()
            {
                event["signal"] = super::report::signal_fields(s);
            }
        } else {
            event.set("unavailable", true);
        }
        event.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::read_signal;
    use avr_control::{
        Compression, DynamicVolume,
        owned::{Signal, Zone},
    };
    use json_values::Json;

    #[test]
    fn private_input_aliases_are_stable_and_limited_to_one_capture() {
        let mut recorder = Recorder::default();
        let mut reading = Reading::default();
        for (input, expected) in [
            ("Private A", "Input 1"),
            // Factory labels can be public. Raw protocol codes are still aliases.
            ("Blu-ray", "Blu-ray"),
            ("BD", "Input 2"),
            ("Private B", "Input 3"),
            ("Private A", "Input 1"),
        ] {
            reading.zone.input = input.into();
            let line = recorder.line(Some(&reading), 12, 31, false);
            assert!(!line.contains("Private"));
            let event = Json::parse(line).unwrap();
            assert_eq!(event["zone"]["input"], expected);
            assert_eq!(event["read_ms"], 19);
        }
        reading.zone.input = "Private B".into();
        let fresh = Recorder::default().line(Some(&reading), 0, 0, false);
        assert_eq!(Json::parse(fresh).unwrap()["zone"]["input"], "Input 1");
        let missing = Json::parse(recorder.line(None, 1, 4, false)).unwrap();
        assert_eq!(
            missing,
            json!({"at_ms": 4, "read_ms": 3, "unavailable": true})
        );
    }

    #[test]
    fn signal_round_trip_distinguishes_unknown_from_off() {
        let signal = Signal {
            codec: "PCM".into(),
            sample_rate: "48 kHz".into(),
            channels: vec!["FL".into(), "FR".into()],
            compression: Some(Compression::Automatic),
            dynamic_volume: Some(DynamicVolume::Light),
            dynamic_eq: Some(false),
            loudness: None,
            hdmi_in: "1080p".into(),
            hdr_out: "HDR".into(),
            ..Signal::default()
        };
        let mut reading = Reading {
            zone: Zone {
                power: Power::On,
                input: "BD".into(),
                ..Zone::default()
            },
            signal: Some(signal.clone()),
        };
        let mut recorder = Recorder::default();
        let mut event = Json::parse(recorder.line(Some(&reading), 5, 9, true)).unwrap();
        assert_eq!(event["combined"], true);
        assert_eq!(read_signal(&event["signal"]), Ok(signal));
        event["signal"]["compression"] = json!("unsupported");
        assert!(read_signal(&event["signal"]).is_err());
        reading.zone.power = Power::Standby;
        let off = Json::parse(recorder.line(Some(&reading), 9, 12, true)).unwrap();
        assert!(off.get("signal").is_none());
    }
}
