//! A complete line from the optional desktop player launchers. The display
//! owns only fields it uses. Device sessions and transport stay outside.
use super::{Player, PlayerKind};
use puck_dial::model::Playback;
use puck_room::device::cast_inactive;
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Sample {
    pub session: u32,
    pub stopped: bool,
    pub demo: bool,
    pub unavailable: bool,
    #[serde(default = "immediate", deserialize_with = "read_age")]
    pub read_ms: Option<u64>,
    pub cast_app_id: Option<String>,
    pub active_input: Option<bool>,
    pub hdmi_standby: Option<bool>,
    pub muted: Option<bool>,
    pub volume_level: Option<f64>,
    #[serde(deserialize_with = "playback")]
    pub playback: Media,
}

// The direct viewer omits the read latency. An explicitly invalid age
// revokes the reading, but only after checking the session it belongs to.
fn immediate() -> Option<u64> {
    Some(0)
}

fn read_age<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_u64())
}

// Cast reports a null player between sessions. The receiver and app can
// still be available while there is no playback to time.
fn playback<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Media, D::Error> {
    Ok(Option::<Media>::deserialize(d)?.unwrap_or_default())
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Media {
    pub state: String,
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub rate: Option<f64>,
    pub stream_type: Option<String>,
    pub title: Option<String>,
    pub content_type: Option<String>,
    pub codecs: Option<String>,
    pub model: Option<String>,
    pub artist: Option<String>,
    pub media_type: Option<String>,
    pub source_id: Option<i64>,
}

impl Media {
    pub fn status(&self) -> &'static str {
        match self.state.as_str() {
            "PLAYING" => "Playing",
            "PAUSED" => "Paused",
            "BUFFERING" => "Buffering",
            "IDLE" => "Idle",
            "STOPPED" => "Stopped",
            "STANDBY" => "Standby",
            "UNKNOWN" => "Unknown state",
            _ => "No media report",
        }
    }
}

impl Sample {
    pub fn app(&self) -> &str {
        self.cast_app_id.as_deref().unwrap_or_default()
    }

    pub fn player(&self, kind: PlayerKind, at: u64) -> Player {
        let cast = kind == PlayerKind::Cast;
        let mut player = Player {
            read_ms: self.read_ms.unwrap_or_default(),
            inactive: cast && cast_inactive(self.active_input, self.hdmi_standby),
            ..Default::default()
        };
        player.clock.sampled_at = at;
        let media = &self.playback;
        let live = media.stream_type.as_deref() == Some("LIVE");
        let Some(clock) =
            Playback::from_report(&media.state, live, media.position_ms, media.duration_ms, at)
        else {
            return player;
        };
        player.clock = clock;
        player.status = media.status().into();
        if cast {
            let content = media.content_type.as_deref().unwrap_or_default();
            player.audio_only = content.starts_with("audio/");
            let codecs = media.codecs.as_deref().unwrap_or_default();
            let format = if codecs.is_empty() { content } else { codecs };
            if !format.is_empty() {
                player.format = format!("Cast  {format}");
            }
        }
        if live {
            player.notice = "Live".into();
        } else if clock.duration != 0 {
            player.rate = media.rate.filter(|v| *v > 0.).unwrap_or_default();
        } else if !cast && let Some(value) = media.position_ms {
            player.notice = super::elapsed(value);
        }
        player
    }
}
