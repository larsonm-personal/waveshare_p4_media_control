//! Compose the direct receiver readout. The live room has its own
//! controls but shares the audio and HDMI text rules.
use avr_control::{Power, owned::Reading};
use puck_dial::model::{Face, Settings, signal};

pub fn idle(reason: &str, settings: Settings) -> Face {
    let mut f = Face {
        settings,
        observer: "DENON DIRECT".into(),
        source: "Main zone".into(),
        ..Face::default()
    };
    f.audio = if reason == "Connecting" {
        "Connecting"
    } else {
        "No data"
    }
    .into();
    if reason == "Reading expired" {
        f.notice = reason.into();
        f.warning = true;
    }
    f
}
pub fn describe(r: &Reading, settings: Settings) -> Face {
    let mut f = idle("", settings);
    let z = &r.zone;
    if z.power == Power::Standby {
        f.audio = "Standby".into();
        return f;
    }
    if !z.input.is_empty() {
        f.source.clone_from(&z.input);
    }
    if let Some(db) = z.db {
        f.show_db(db);
    }
    f.muted = z.muted.unwrap_or_default();
    f.audio = if settings.show_audio && !z.mode.is_empty() {
        format!("Mode  {}", z.mode)
    } else {
        String::new()
    };
    if let Some(s) = &r.signal {
        if settings.show_audio && !s.codec.is_empty() {
            if s.channels.is_empty() {
                f.detail.push_str("Signal  ");
            }
            signal::append_audio(&mut f.detail, &s.codec, &s.channels, &s.sample_rate);
        }
        let input = signal::hdmi(&s.hdmi_in, &s.hdr_in);
        let output = signal::hdmi(&s.hdmi_out, &s.hdr_out);
        fn value(text: &str) -> &str {
            if text.is_empty() { "--" } else { text }
        }
        if !s.hdr_in.is_empty() || !s.hdr_out.is_empty() {
            f.video = format!("{} > {}", value(&input), value(&output));
        } else if !input.is_empty() || !output.is_empty() {
            f.video = format!("In {}  /  Out {}", value(&input), value(&output));
        }
    }
    f
}
