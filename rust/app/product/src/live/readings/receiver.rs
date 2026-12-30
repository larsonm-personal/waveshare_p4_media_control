//! Conversion at the receiver boundary. Reuse storage for ordinary polls.
//! A command awaiting confirmation keeps its exact previous sample via Arc.
use super::Players;
use crate::{prelude::*, room::route_key};
use media_clients::denon::{Compression, DynamicVolume, Power, Reading as Receiver, Signal};
use puck_policy::model::Face;
use std::{fmt::Write, sync::Arc};

pub fn public_reading(reading: &Receiver) -> Json {
    let z = &reading.zone;
    let mut value = obj!("on"=>z.power==Power::On);
    if z.power == Power::Standby {
        return value;
    }
    value.set("input", z.input.as_str());
    value.set("sound", z.mode.as_str());
    if let Some(db) = z.db {
        value.set("db", db);
    }
    if let Some(mute) = z.muted {
        value.set("muted", mute);
    }
    if let Some(s) = &reading.signal {
        value.set("signal", signal_fields(s));
    }
    if let Some(issue) = reading.compression_block(Some(Compression::Automatic)) {
        value.set("compression_limit", issue);
    }
    value
}
pub fn signal_fields(s: &Signal) -> Json {
    let mut v = json!({
        "codec": s.codec, "rate": s.sample_rate,
        "hdmi_in": s.hdmi_in, "hdmi_out": s.hdmi_out,
        "loudness": s.loudness, "dynamic_eq": s.dynamic_eq,
    });
    if !s.channels.is_empty() {
        v.set("channels", s.channels.clone());
    }
    if !s.hdr_in.is_empty() {
        v.set("hdr_in", s.hdr_in.as_str());
    }
    if !s.hdr_out.is_empty() {
        v.set("hdr_out", s.hdr_out.as_str());
    }
    if let Some(c) = s.compression {
        v.set("compression", c.label());
    }
    if let Some(d) = s.dynamic_volume {
        v.set("dynamic_volume", d.label());
    }
    v
}

pub fn read_signal(value: &Json) -> Result<Signal> {
    let mut signal = Signal::default();
    fill_signal(&mut signal, value)?;
    Ok(signal)
}
fn fill_signal(s: &mut Signal, v: &Json) -> Result<()> {
    s.compression = if v["compression"].is_null() {
        None
    } else {
        Some(Compression::named(v["compression"].text()).ok_or("Unknown receiver setting.")?)
    };
    s.dynamic_volume = if v["dynamic_volume"].is_null() {
        None
    } else {
        Some(DynamicVolume::named(v["dynamic_volume"].text()).ok_or("Unknown receiver setting.")?)
    };
    s.loudness = v["loudness"].as_bool();
    s.dynamic_eq = v["dynamic_eq"].as_bool();
    v["codec"].text().clone_into(&mut s.codec);
    v["rate"].text().clone_into(&mut s.sample_rate);
    v["hdmi_in"].text().clone_into(&mut s.hdmi_in);
    v["hdr_in"].text().clone_into(&mut s.hdr_in);
    v["hdmi_out"].text().clone_into(&mut s.hdmi_out);
    v["hdr_out"].text().clone_into(&mut s.hdr_out);
    let channels = v["channels"].entries();
    s.channels.resize_with(channels.len(), String::new);
    for (name, value) in s.channels.iter_mut().zip(channels) {
        value.text().clone_into(name);
    }
    Ok(())
}

fn powered(r: &mut Receiver, v: &Json) {
    r.zone.power = Power::On;
    v["input"].text().clone_into(&mut r.zone.input);
    v["sound"].text().clone_into(&mut r.zone.mode);
    r.zone.db = v["db"].as_f64();
    r.zone.muted = v["muted"].as_bool();
    let signal = &v["signal"];
    if !r.zone.view().can_read_signal()
        || !signal.is_object()
        || fill_signal(r.signal.get_or_insert_with(Signal::default), signal).is_err()
    {
        r.signal = None;
    }
}

/// Convert a single device record for the read-only trace recorder.
pub fn read_denon(device: &Json) -> Option<Receiver> {
    let mut reading = Receiver::default();
    if device["on"].as_bool()? {
        powered(&mut reading, device);
    }
    Some(reading)
}

fn channel_layout(channels: &[String]) -> Option<(usize, usize)> {
    let mut count = 0;
    let mut sub = 0;
    for name in channels {
        match name.as_str() {
            "LFE" => sub = 1,
            "FL" | "C" | "FR" | "SL" | "SR" | "SB" | "SBL" | "SBR" => count += 1,
            _ => return None,
        }
    }
    (count > 0).then_some((count, sub))
}
fn append_audio(text: &mut String, s: &Signal) {
    if s.codec.is_empty() {
        return;
    }
    text.push_str(&s.codec);
    if let Some((count, sub)) = channel_layout(&s.channels) {
        write!(text, "  {count}.{sub}").expect("write to string");
    }
    if !s.sample_rate.is_empty() {
        text.push_str("  ");
        text.push_str(&s.sample_rate);
    }
}
pub fn audio_signal(s: &Signal) -> String {
    let mut text = String::new();
    append_audio(&mut text, s);
    text
}
fn append_hdmi(text: &mut String, resolution: &str, range: &str) {
    text.push_str(resolution);
    if !resolution.is_empty() && !range.is_empty() {
        text.push(' ');
    }
    text.push_str(range);
}
pub fn hdmi_signal(resolution: &str, range: &str) -> String {
    let mut text = String::new();
    append_hdmi(&mut text, resolution, range);
    text
}

impl Players {
    pub(super) fn receive(&mut self, face: &mut Face, device: &Json, ceiling: Option<f64>) {
        face.controls.volume = false;
        face.muted = false;
        "--".clone_into(&mut face.volume);
        face.units.clear();
        face.level = 0;
        face.audio.clear();
        face.video.clear();
        self.input.clear();
        match device["on"].as_bool() {
            None => {
                self.receiver = None;
                "Denon".clone_into(&mut face.source);
                face.audio.push_str(if device["stale"].enabled() {
                    "Reading expired"
                } else {
                    "No receiver data"
                });
                return;
            }
            Some(false) => {
                if self
                    .receiver
                    .as_ref()
                    .is_none_or(|r| r.zone.power != Power::Standby)
                {
                    self.receiver = Some(Arc::default());
                }
                "Standby".clone_into(&mut face.source);
                face.audio.push_str("Receiver off");
                return;
            }
            Some(true) => {}
        }
        let reading = Arc::make_mut(self.receiver.get_or_insert_with(Arc::default));
        powered(reading, device);
        let zone = &reading.zone;
        self.input.push_str(route_key(&zone.input));
        let source = if self.input.is_empty() {
            "Denon"
        } else {
            &self.input
        };
        source.clone_into(&mut face.source);
        if let Some(db) = zone.db {
            face.db_range(db, ceiling.unwrap_or(18.), -80.);
        }
        face.muted = zone.muted.unwrap_or(false);
        if let Some(s) = &reading.signal {
            if face.settings.show_audio {
                append_audio(&mut face.audio, s);
            }
            append_hdmi(&mut face.video, &s.hdmi_in, &s.hdr_in);
        }
        // Partial values are useful to the display but never authorize a write.
        if zone.input.is_empty() || zone.db.is_none() || zone.muted.is_none() {
            self.receiver = None;
        } else {
            face.controls.volume = ceiling.is_some();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reuse_keeps_a_pending_sample_immutable_and_drops_missing_fields() {
        let mut players = Players::default();
        let mut face = Face::default();
        let mut value = json!({"on":true,"input":"BD","db":-40,"muted":true,"sound":"STEREO","signal":{"codec":"PCM","channels":["FL","FR"],"dynamic_eq":true,"rate":"48 kHz"}});
        players.receive(&mut face, &value, None);
        let first = Arc::as_ptr(players.receiver.as_ref().unwrap());
        players.receive(&mut face, &value, None);
        assert_eq!(first, Arc::as_ptr(players.receiver.as_ref().unwrap()));
        let previous = players.receiver.clone().unwrap();
        value["db"] = json!(-42.5);
        value["signal"] = json!({"codec":"DTS","channels":["C"]});
        players.receive(&mut face, &value, Some(-20.));
        let current = players.receiver.as_ref().unwrap();
        assert!(!Arc::ptr_eq(&previous, current));
        assert_eq!(previous.zone.db, Some(-40.));
        assert_eq!(previous.signal.as_ref().unwrap().codec, "PCM");
        assert_eq!(current.zone.db, Some(-42.5));
        let signal = current.signal.as_ref().unwrap();
        assert_eq!(signal.channels, ["C"]);
        assert!(signal.sample_rate.is_empty());
        assert_eq!(signal.dynamic_eq, None);
        value["signal"]["compression"] = json!("unknown");
        players.receive(&mut face, &value, None);
        assert!(players.receiver.as_ref().unwrap().signal.is_none());
        value["muted"] = Json::Null;
        players.receive(&mut face, &value, Some(-20.));
        assert!(!face.controls.volume);
        assert!(players.receiver.is_none());
        assert_eq!(face.volume, "-42.5");
    }
}
