//! Webmin's device schema. A stale value and a failed read have different
//! meanings. Neither may reveal a previously active app or input.
use super::*;
use crate::prelude::*;

impl<T> Status<T> {
    fn write(&self, out: &mut Json, device: Endpoint, encode: impl FnOnce(&T) -> Json) {
        let value = match self {
            Self::Missing => return,
            Self::Stale => json!({"stale": true}),
            Self::Failed(error) => json!({"error": error}),
            Self::Ready(r) => encode(r),
        };
        out.set(device.key(), value);
    }
}

impl DeviceReports {
    pub fn receiver_report(&self) -> Option<Json> {
        self.receiver.public()
    }

    pub fn public(&self) -> Json {
        let mut out = Json::object();
        if let Some(r) = self.receiver_report() {
            out.set(Denon.key(), r);
        }
        self.tv.write(&mut out, Tv, |r| television(r));
        self.shield.write(&mut out, Shield, |r| {
            shield(r, !self.keys.shield.is_empty())
        });
        self.cast.write(&mut out, Cast, |r| cast_report(r));
        if let Some(a) = self.assistant.current() {
            if let Some(message) = a.notice {
                out.set("home_assistant_notice", message);
            }
            if !a.paused {
                out.set("ir_ready", true);
                out.set("lighting_scenes", json!(a.lighting.as_deref()));
            }
        }
        self.assistant.write(&mut out, Assistant, |a| {
            let mut switches = Json::Null;
            for (role, power) in &a.switches {
                let state = match power {
                    Power::On => "on",
                    Power::Off => "off",
                    Power::Unknown => "unavailable",
                };
                switches.set(role, json!({"state": state}));
            }
            switches
        });
        out
    }
}

fn television(r: &webos::Reading) -> Json {
    let mut view = json!({ "model": r.model, "power": r.power, "buttons": r.buttons });
    if let Some(on) = r.on {
        view.set("on", on);
    }
    if r.on == Some(true) {
        if !r.app.is_empty() {
            view.set("app_id", r.app.as_str());
        }
        if !r.sound.is_empty() {
            view.set("sound_output", r.sound.as_str());
        }
        if r.input_unresolved {
            view.set("input_unresolved", true);
        } else if !r.input.is_empty() {
            view.set("input_id", r.input.as_str());
            view.set("input_label", json!(r.inputs.get(&r.input)));
        }
    }
    view
}

fn shield(r: &android::Reading, buttons: bool) -> Json {
    let model = if r.model.is_empty() {
        "Shield"
    } else {
        &r.model
    };
    let mut view = json!({
        "model": model,
        "app_id": r.app,
        "buttons": buttons,
        "revision": r.revision
    });
    if let Some(on) = r.on {
        view.set("on", on);
    }
    view
}

pub(super) fn caption_counts(row: &mut Json, tracks: Option<cast::Captions>) {
    if let Some(c) = tracks {
        row.set(
            "captions",
            json!({ "listed": c.listed, "selected": c.selected }),
        );
    }
}

fn cast_report(r: &cast::Reading) -> Json {
    let mut result = json!({ "playback": null });
    if let Some(on) = r.active_input {
        result.set("active_input", on);
    }
    if let Some(off) = r.hdmi_standby {
        result.set("hdmi_standby", off);
    }
    if let Some(p) = &r.playback {
        let mut view = json!({ "state": p.state });
        if let Some(v) = p.position_ms {
            view.set("position_ms", v);
        }
        if let Some(v) = p.duration_ms {
            view.set("duration_ms", v);
        }
        if p.live {
            view.set("stream_type", "LIVE");
        }
        if !p.codecs.is_empty() {
            view.set("codecs", p.codecs.as_str());
        }
        caption_counts(&mut view, cast_captions(r));
        result["playback"] = view;
    }
    result
}
