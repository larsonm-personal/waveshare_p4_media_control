//! Derive the public receiver fields and face labels from a single sample.
//! Pending commands retain the reading that authorized the operation.
use super::Players;
use avr_control::Power;
use avr_control::owned::Reading as Receiver;
use puck_dial::model::{Face, signal};
use puck_room::route_key;
use std::sync::Arc;

impl Players {
    pub(super) fn receive(
        &mut self,
        face: &mut Face,
        reading: Option<&Arc<Receiver>>,
        expired: bool,
        ceiling: Option<f64>,
    ) {
        face.controls.volume = false;
        face.muted = false;
        "--".clone_into(&mut face.volume);
        face.units.clear();
        face.level = 0;
        face.audio.clear();
        face.video.clear();
        self.input.clear();
        self.receiver = reading.cloned();
        let Some(reading) = reading else {
            "Denon".clone_into(&mut face.source);
            face.audio.push_str(if expired {
                "Reading expired"
            } else {
                "No receiver data"
            });
            return;
        };
        if reading.zone.power == Power::Standby {
            "Standby".clone_into(&mut face.source);
            face.audio.push_str("Receiver off");
            return;
        }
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
                signal::append_audio(&mut face.audio, &s.codec, &s.channels, &s.sample_rate);
            }
            signal::append_hdmi(&mut face.video, &s.hdmi_in, &s.hdr_in);
        }
        // Partial values are useful to the display but never authorize a write.
        if zone.input.is_empty() || zone.db.is_none() || zone.muted.is_none() {
            self.receiver = None;
        } else {
            face.controls.volume = ceiling.is_some();
        }
    }
}
