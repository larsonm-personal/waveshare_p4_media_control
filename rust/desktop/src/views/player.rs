use super::*;
use puck_policy::model::View;
use puck_product::{
    live::{cast_inactive, playback_clock},
    receiver::Player,
};

fn flag(v: &Json) -> &'static str {
    match v.as_bool() {
        None => "--",
        Some(true) => "Yes",
        Some(false) => "No",
    }
}
fn state(media: &Json) -> &'static str {
    match media["state"].text() {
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
fn elapsed(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}
fn time(v: &Json) -> String {
    v.as_u64().map(elapsed).unwrap_or_else(|| "--".into())
}
fn report(line: &Json, kind: PlayerKind, at: u64) -> Player {
    let cast = kind == PlayerKind::Cast;
    let mut p = Player {
        read_ms: line["read_ms"].as_u64().unwrap_or_default(),
        inactive: cast && cast_inactive(line),
        ..Default::default()
    };
    p.clock.sampled_at = at;
    let media = &line["playback"];
    let Some(clock) = playback_clock(media, at) else {
        return p;
    };
    p.clock = clock;
    p.status = state(media).into();
    if cast {
        let content = media["content_type"].text();
        p.audio_only = content.starts_with("audio/");
        let codecs = media["codecs"].text();
        let format = if codecs.is_empty() { content } else { codecs };
        if !format.is_empty() {
            p.format = format!("Cast  {format}");
        }
    }
    if media["stream_type"] == "LIVE" {
        p.notice = "Live".into();
    } else if clock.duration != 0 {
        p.rate = media["rate"]
            .as_f64()
            .filter(|v| *v > 0.)
            .unwrap_or_default();
    } else if !cast && let Some(value) = media["position_ms"].as_u64() {
        p.notice = elapsed(value);
    }
    p
}
fn times(d: &mut Dashboard, media: &Json) {
    let position = &media["position_ms"];
    let duration = &media["duration_ms"];
    d.rows[1].1 = time(position);
    d.rows[2].1 = time(duration);
    if let Some(pos) = position.as_u64() {
        if d.face.progress >= 0
            && let Some(total) = duration.as_u64()
        {
            d.rows[3].1 = elapsed(total.saturating_sub(pos));
            d.face.detail = format!("{}  /  {}", d.rows[1].1, d.rows[2].1);
        } else {
            d.face.detail = "Elapsed time".into();
            d.note = "Duration unknown".into();
        }
    }
}
#[derive(Default)]
pub struct PlayerView {
    pub kind: PlayerKind,
    session: u32,
    reports: Reports,
    latest: Json,
    pub playback: Player,
    stopped: bool,
}
impl PlayerView {
    pub fn new(kind: PlayerKind, session: u32) -> Self {
        Self {
            kind,
            session,
            ..Default::default()
        }
    }
    pub fn feed(&mut self, bytes: &[u8], now: u64) {
        for (at, mut line) in self.reports.feed(bytes, now) {
            if self.session != 0 {
                if line["session"] != self.session {
                    continue;
                }
                if line["stopped"] == true {
                    self.finish();
                    continue;
                }
            }
            if !line.is_object() || line.contains("read_ms") && !line["read_ms"].is_u64() {
                line = json!({"unavailable":true});
            }
            self.playback = report(&line, self.kind, at);
            self.latest = line;
        }
    }
    pub fn finish(&mut self) {
        self.stopped = true;
    }
    pub fn app(&self) -> &str {
        self.latest["cast_app_id"].text()
    }
    pub fn snapshot(&self, now: u64, settings: Settings) -> Dashboard {
        use PlayerKind::*;
        let mut d = Dashboard::default();
        let line = &self.latest;
        d.face.settings = settings;
        d.face.view = View::Playback;
        d.face.observer = format!(
            "{} {}",
            self.kind.name().to_ascii_uppercase(),
            if line["demo"] == true {
                "DEMO"
            } else {
                "DIRECT"
            }
        );
        d.rows = if self.kind == Cast {
            [
                row("Cast app", "--"),
                row("HDMI active", "--"),
                row("Standby", "--"),
                row("Player level", "--"),
            ]
        } else {
            [
                row("Player", if self.kind == Disc { "Panasonic" } else { "--" }),
                row("Elapsed", "--"),
                row("Duration", "--"),
                row("Remaining", "--"),
            ]
        };
        let p = &self.playback;
        if self.stopped || line.is_null() || line["unavailable"] == true || !p.fresh(now) {
            d.status = if self.stopped {
                "Reader stopped".into()
            } else if line.is_null() {
                "Connecting".into()
            } else if line["unavailable"] == true {
                format!("{} unavailable", self.kind.name())
            } else {
                "Reading expired".into()
            };
            d.note = if self.stopped {
                "Restart the viewer to retry"
            } else {
                "Waiting for the player"
            }
            .into();
            d.face.source.clone_from(&d.status);
            d.face.warning = self.stopped || !line.is_null();
            return d;
        }
        d.connected = true;
        let media = &line["playback"];
        d.status = state(media).into();
        d.face.source.clone_from(&d.status);
        let track = !p.status.is_empty();
        if track {
            p.show_clock(&mut d.face, now);
            d.face.notice.clone_from(&p.notice);
        }
        match self.kind {
            Disc => {
                d.note = if media["state"] == "STOPPED" {
                    "Menu or no disc possible"
                } else {
                    "Disc player only"
                }
                .into();
                if track {
                    times(&mut d, media);
                }
            }
            Heos => {
                d.rows[0].1 = shown(media["model"].text()).into();
                if !track {
                    return d;
                }
                times(&mut d, media);
                let source = &media["source_id"];
                let id = if source.is_i64() || source.is_u64() {
                    source.to_string()
                } else {
                    "--".into()
                };
                let kind = media["media_type"].text();
                let title = media["title"].text();
                let artist = media["artist"].text();
                if !title.is_empty() {
                    d.face.detail = title.into();
                }
                if settings.show_audio {
                    d.face.audio = if artist.is_empty() { kind } else { artist }.into();
                }
                d.extra_rows = [
                    row("Media type", shown(kind)),
                    row("Source ID", id),
                    row("Title", shown(title)),
                    row("Artist", shown(artist)),
                ];
                if d.note.is_empty() {
                    d.note = if d.face.progress < 0 {
                        "No timing reported"
                    } else {
                        "HEOS playback"
                    }
                    .into();
                }
            }
            Cast => {
                d.rows[0].1 = shown(self.app()).into();
                d.rows[1].1 = flag(&line["active_input"]).into();
                d.rows[2].1 = flag(&line["hdmi_standby"]).into();
                if let Some(n) = line["volume_level"]
                    .as_f64()
                    .filter(|n| (0.0..=1.0).contains(n))
                {
                    d.rows[3].1 = format!("{}%", (n * 100.).round());
                }
                d.face.detail = media["title"].string();
                let content = media["content_type"].text();
                let codecs = media["codecs"].text();
                if if content.starts_with("audio/") {
                    settings.show_audio
                } else {
                    settings.show_video
                } {
                    d.face.audio = content.into();
                    d.face.video = codecs.into();
                }
                d.note = "Cast session only".into();
                d.extra_rows = [
                    row("Stream", shown(media["stream_type"].text())),
                    row("Media type", shown(content)),
                    row("Codecs", shown(codecs)),
                    row("Player mute", flag(&line["muted"])),
                ];
            }
        }
        d
    }
}
