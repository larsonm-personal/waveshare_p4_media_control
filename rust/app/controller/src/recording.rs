//! Convert recorded public device values at the replay boundary.
//! Decode captured values once, before entering the dial.
use crate::{
    live::{CastMedia, Readings, ShieldReading, TvReading, cast_inactive},
    prelude::*,
};
use avr_control::Power;
use avr_control::owned::{Reading, Zone};
use puck_room::device::read_signal;
use std::sync::Arc;

fn decode(v: &Json) -> Option<Reading> {
    if !v["on"].as_bool()? {
        return Some(Reading::default());
    }
    let zone = Zone {
        power: Power::On,
        input: v["input"].string(),
        mode: v["sound"].string(),
        db: v["db"].as_f64(),
        muted: v["muted"].as_bool(),
    };
    let signal = if zone.view().can_read_signal() && v["signal"].is_object() {
        read_signal(&v["signal"]).ok()
    } else {
        None
    };
    Some(Reading { zone, signal })
}

pub struct Recorded<'a> {
    values: Readings<'a>,
    receiver: Option<Arc<Reading>>,
    lighting: Vec<String>,
}
impl<'a> Recorded<'a> {
    pub fn new(devices: &'a Json) -> Self {
        let expired = &devices["expired_inputs"];
        let tv = &devices["tv"];
        let shield = &devices["shield"];
        let cast = &devices["cast"];
        let media = &cast["playback"];
        let current = !tv["stale"].enabled() && !tv["input_unresolved"].enabled();
        let values = Readings {
            receiver_stale: devices["denon"]["stale"].enabled(),
            receiver_expired: expired.contains("denon"),
            inputs_expired: expired.fields().next().is_some() || !expired.entries().is_empty(),
            tv: TvReading {
                on: tv["on"].as_bool(),
                input: if current { tv["input_id"].text() } else { "" },
                foreground: current && !tv["app_id"].text().is_empty(),
            },
            shield: ShieldReading {
                on: shield["on"].as_bool(),
                buttons: shield["buttons"].enabled(),
                app: shield["app_id"].text(),
            },
            cast: if media.is_object()
                && !cast_inactive(
                    cast["active_input"].as_bool(),
                    cast["hdmi_standby"].as_bool(),
                ) {
                Some(CastMedia {
                    state: media["state"].text(),
                    codecs: media["codecs"].text(),
                    live: media["stream_type"] == "LIVE",
                    position: media["position_ms"].as_u64(),
                    duration: media["duration_ms"].as_u64(),
                })
            } else {
                None
            },
            ir_ready: devices["ir_ready"].enabled(),
            ..Default::default()
        };
        let mut lighting: Vec<_> = devices["lighting_scenes"]
            .entries()
            .iter()
            .map(JsonExt::string)
            .collect();
        lighting.sort_unstable();
        lighting.dedup();
        Self {
            values,
            receiver: decode(&devices["denon"]).map(Arc::new),
            lighting,
        }
    }

    pub fn readings(&self) -> Readings<'_> {
        Readings {
            receiver: self.receiver.as_ref(),
            lighting: &self.lighting,
            ..self.values
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::Players;
    use puck_config::files::factory;
    use puck_dial::model::Face;
    #[test]
    fn replay_preserves_an_unresolved_tv_route() {
        let mut view = json!({"tv":{"on":true,"app_id":"shared","input_unresolved":true}});
        let source = Recorded::new(&view).readings().tv.source();
        assert!(!source.app && source.input.is_empty());
        view["tv"]["input_unresolved"] = json!(false);
        assert!(Recorded::new(&view).readings().tv.source().app);
    }

    #[test]
    fn reuse_keeps_a_pending_sample_immutable_and_drops_missing_fields() {
        let mut players = Players::default();
        let installed = factory();
        let cfg = &installed.model;
        let mut face = Face::default();
        let mut value = json!({"denon":{"on":true,"input":"BD","db":-40,"muted":true,"sound":"STEREO","signal":{"codec":"PCM","channels":["FL","FR"],"dynamic_eq":true,"rate":"48 kHz"}}});
        let devices = Recorded::new(&value);
        players.read(cfg, &mut face, devices.readings());
        let first = Arc::as_ptr(devices.receiver.as_ref().unwrap());
        players.read(cfg, &mut face, devices.readings());
        assert_eq!(first, Arc::as_ptr(players.receiver.as_ref().unwrap()));
        let previous = players.receiver.clone().unwrap();
        value["denon"]["db"] = json!(-42.5);
        value["denon"]["signal"] = json!({"codec":"DTS","channels":["C"]});
        players.read(cfg, &mut face, Recorded::new(&value).readings());
        let current = players.receiver.as_ref().unwrap();
        assert!(!Arc::ptr_eq(&previous, current));
        assert_eq!(previous.zone.db, Some(-40.));
        assert_eq!(previous.signal.as_ref().unwrap().codec, "PCM");
        assert_eq!(current.zone.db, Some(-42.5));
        let signal = current.signal.as_ref().unwrap();
        assert_eq!(signal.channels, ["C"]);
        assert!(signal.sample_rate.is_empty());
        assert_eq!(signal.dynamic_eq, None);
        value["denon"]["signal"]["compression"] = json!("unknown");
        players.read(cfg, &mut face, Recorded::new(&value).readings());
        assert!(players.receiver.as_ref().unwrap().signal.is_none());
        value["denon"]["muted"] = Json::Null;
        players.read(cfg, &mut face, Recorded::new(&value).readings());
        assert!(!face.controls.volume);
        assert!(players.receiver.is_none());
        assert_eq!(face.volume, "-42.5");
    }
}
