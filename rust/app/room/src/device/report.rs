//! Public fields for the diagnostic view and recordings. Keep credentials,
//! network handles and the body of a learned IR command out of this module.
use super::Order;
use crate::audio_value;
use avr_control::owned::{Reading as Receiver, Signal};
use avr_control::{Command as Avr, Compression, DynamicVolume, Power};
use json_values::{Json, JsonExt, json};

pub fn public_reading(reading: &Receiver) -> Json {
    let z = &reading.zone;
    let mut value = json!({ "on": z.power == Power::On });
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
pub(super) fn signal_fields(s: &Signal) -> Json {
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

pub fn read_signal(v: &Json) -> Result<Signal, String> {
    let compression = if v["compression"].is_null() {
        None
    } else {
        Some(Compression::named(v["compression"].text()).ok_or("Unknown receiver setting.")?)
    };
    let dynamic_volume = if v["dynamic_volume"].is_null() {
        None
    } else {
        Some(DynamicVolume::named(v["dynamic_volume"].text()).ok_or("Unknown receiver setting.")?)
    };
    Ok(Signal {
        compression,
        dynamic_volume,
        loudness: v["loudness"].as_bool(),
        dynamic_eq: v["dynamic_eq"].as_bool(),
        codec: v["codec"].string(),
        sample_rate: v["rate"].string(),
        hdmi_in: v["hdmi_in"].string(),
        hdr_in: v["hdr_in"].string(),
        hdmi_out: v["hdmi_out"].string(),
        hdr_out: v["hdr_out"].string(),
        channels: v["channels"].entries().iter().map(Json::string).collect(),
    })
}

impl Order {
    // Explicit public projection. IR destinations and learned codes are never serialized.
    pub fn describe(&self) -> Json {
        let mut out = json!({"device":self.device(),"key":self.key()});
        if self.routed() {
            out.set("routed", true);
        }
        if self.check_tv() {
            out.set("check_tv_input", true);
        }
        match self {
            Self::Volume { db, ceiling } => {
                out.set("db", *db);
                out.set("ceiling_db", *ceiling);
            }
            Self::Mute { muted, ceiling } => {
                out.set("muted", *muted);
                out.set("ceiling_db", *ceiling);
            }
            Self::ReceiverInput(s) | Self::TvInput(s) => out.set("input", s.as_str()),
            Self::ReceiverMenu(s) => out.set("value", s.as_str()),
            Self::ReceiverPower(on) | Self::TvPower(on) | Self::Outlet(_, on) => {
                out.set("value", if *on { "on" } else { "off" })
            }
            Self::Audio(v) => out.set("value", audio_value(*v)),
            Self::Compression(v) => out.set("value", audio_value(Avr::Compression(*v))),
            _ => {}
        }
        if let Self::Light(target) | Self::Outlet(target, _) | Self::Check(target) = self {
            out.set("target", target.as_str());
        }
        out
    }
}
