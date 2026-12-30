use super::*;
use denon_client::{Power, Reading};
use puck_dial::model::db_text;
use puck_monitor::Poll;

pub fn shown(value: &str) -> &str {
    if value.is_empty() { "--" } else { value }
}
pub fn toggle(v: Option<bool>) -> &'static str {
    match v {
        None => "--",
        Some(true) => "On",
        Some(false) => "Off",
    }
}
pub fn idle(reason: &str, settings: Settings) -> Dashboard {
    Dashboard {
        face: puck_monitor::idle(reason, settings),
        status: reason.into(),
        note: "Direct LAN  /  Read only".into(),
        rows: [
            row("Power", "Unknown"),
            row("Input", "--"),
            row("Volume", "--"),
            row("Mute", "--"),
        ],
        ..Default::default()
    }
}
pub fn denon(reading: &Reading, settings: Settings) -> Dashboard {
    let z = &reading.zone;
    let volume =
        z.db.map_or_else(|| "--".to_owned(), |v| format!("{} dB", db_text(v)));
    let mut d = Dashboard {
        face: puck_monitor::describe(reading, settings),
        connected: true,
        status: "Connected".into(),
        ..Default::default()
    };
    if z.power == Power::Standby {
        d.rows = [
            row("Power", "Standby"),
            row("Last input", shown(&z.input)),
            row("Last level", volume),
            row("Last mute", toggle(z.muted)),
        ];
        d.note = "Last reported settings".into();
    } else {
        d.rows = [
            row("Power", "On"),
            row("Input", shown(&z.input)),
            row("Volume", volume),
            row("Mute", toggle(z.muted)),
        ];
        d.note = "Main zone  /  Direct LAN".into();
        if let Some(s) = &reading.signal {
            d.extra_rows = [
                row("Compression", s.compression.map_or("--", |c| c.label())),
                row("Dynamic Vol", s.dynamic_volume.map_or("--", |v| v.label())),
                row("Loudness", toggle(s.loudness)),
                row("Dynamic EQ", toggle(s.dynamic_eq)),
            ];
            if !d.face.video.is_empty() {
                d.note = format!("HDMI  {}", d.face.video);
            }
        }
    }
    d
}
pub fn monitor(poll: &Poll, now: u64, settings: Settings) -> Dashboard {
    match poll.reading(now) {
        Some(r) => denon(&r, settings),
        None => idle(poll.unavailable(now), settings),
    }
}

mod player;
mod room;
mod tv;
pub use player::PlayerView;
pub use room::{RoomDemo, RoomWatch, room_dashboard};
pub use tv::{TvDemo, TvView};

mod reports;
use reports::Reports;

fn simulated_poll(poll: &mut Poll, now: u64, disc: bool, app: bool) {
    use denon_client::{Signal, Zone};
    let zone = Zone {
        power: Power::On,
        input: if disc {
            "BD"
        } else if app {
            "TV Audio"
        } else {
            "MPLAY"
        }
        .into(),
        db: Some(-42.5),
        muted: Some(false),
        mode: if disc { "Direct" } else { "Stereo" }.into(),
    };
    let resolution = if app { "" } else { "2160p" };
    let signal = Signal {
        codec: if disc { "DTS-HD MA" } else { "PCM" }.into(),
        sample_rate: "48 kHz".into(),
        hdmi_in: resolution.into(),
        hdmi_out: resolution.into(),
        ..Default::default()
    };
    poll.record(
        Reading {
            zone: zone.clone(),
            signal: None,
        },
        now,
        now,
        true,
    );
    if poll.details().is_some() {
        poll.record(
            Reading {
                zone,
                signal: Some(signal),
            },
            now,
            now,
            true,
        );
    }
}
mod shield;
pub use shield::ShieldRemote;
mod observe;
pub use observe::observed;
pub mod hid;
