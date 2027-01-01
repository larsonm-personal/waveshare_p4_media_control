//! Read-only Cast, HEOS and disc views. The feed is decoded once per line.
//! Room observers use the same player clock as the standalone window.
mod sample;
use super::*;
use puck_dial::model::View;
use puck_monitor::Player;
use sample::{Media, Sample};

fn flag(v: Option<bool>) -> &'static str {
    match v {
        None => "--",
        Some(true) => "Yes",
        Some(false) => "No",
    }
}

fn elapsed(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

fn time(v: Option<u64>) -> String {
    v.map(elapsed).unwrap_or_else(|| "--".into())
}

fn times(d: &mut Dashboard, media: &Media) {
    d.rows[1].1 = time(media.position_ms);
    d.rows[2].1 = time(media.duration_ms);
    if let Some(pos) = media.position_ms {
        if d.face.progress.is_some()
            && let Some(total) = media.duration_ms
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
    latest: Option<Box<Sample>>,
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
        for (at, line) in self.reports.feed::<Box<Sample>>(bytes, now) {
            let mut sample = line.unwrap_or_default();
            if self.session != 0 {
                if sample.session != self.session {
                    continue;
                }
                if sample.stopped {
                    self.stopped = true;
                    continue;
                }
            }
            if sample.read_ms.is_none() {
                *sample = Sample {
                    unavailable: true,
                    ..Default::default()
                };
            }
            self.playback = sample.player(self.kind, at);
            self.latest = Some(sample);
        }
    }

    pub(crate) fn disc_reading(
        &mut self,
        reading: Option<disc_client::Reading>,
        start: u64,
        now: u64,
    ) {
        let sample = Box::new(Sample {
            read_ms: Some(now.saturating_sub(start)),
            unavailable: reading.is_none(),
            playback: reading
                .map(|r| Media {
                    state: r.state.label().into(),
                    position_ms: r.position_ms,
                    duration_ms: r.duration_ms,
                    ..Default::default()
                })
                .unwrap_or_default(),
            ..Default::default()
        });
        self.playback = sample.player(self.kind, now);
        self.latest = Some(sample);
    }

    pub fn finish(&mut self) {
        self.stopped = true;
    }

    pub fn app(&self) -> &str {
        self.latest.as_deref().map_or("", Sample::app)
    }

    fn frame(&self, settings: Settings) -> Dashboard {
        use PlayerKind::*;
        let mut d = Dashboard::default();
        d.face.settings = settings;
        d.face.view = View::Playback;
        let demo = self.latest.as_ref().is_some_and(|sample| sample.demo);
        d.face.observer = format!(
            "{} {}",
            self.kind.name().to_ascii_uppercase(),
            if demo { "DEMO" } else { "DIRECT" }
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
        d
    }

    fn current(&self, now: u64) -> std::result::Result<&Sample, String> {
        if self.stopped {
            return Err("Reader stopped".into());
        }
        let Some(sample) = &self.latest else {
            return Err("Connecting".into());
        };
        if sample.unavailable {
            return Err(format!("{} unavailable", self.kind.name()));
        }
        if !self.playback.fresh(now) {
            return Err("Reading expired".into());
        }
        Ok(sample)
    }

    pub fn snapshot(&self, now: u64, settings: Settings) -> Dashboard {
        let mut d = self.frame(settings);
        let sample = match self.current(now) {
            Ok(sample) => sample,
            Err(status) => {
                d.status = status;
                d.note = if self.stopped {
                    "Restart the viewer to retry"
                } else {
                    "Waiting for the player"
                }
                .into();
                d.face.source.clone_from(&d.status);
                d.face.warning = self.stopped || self.latest.is_some();
                return d;
            }
        };

        d.connected = true;
        let media = &sample.playback;
        d.status = media.status().into();
        d.face.source.clone_from(&d.status);
        let track = !self.playback.status.is_empty();
        if track {
            self.playback.show_clock(&mut d.face, now);
            d.face.notice.clone_from(&self.playback.notice);
        }
        match self.kind {
            PlayerKind::Disc => {
                d.note = if media.state == "STOPPED" {
                    "Menu or no disc possible"
                } else {
                    "Disc player only"
                }
                .into();
                if track {
                    times(&mut d, media);
                }
            }
            PlayerKind::Heos => heos(&mut d, media, track),
            PlayerKind::Cast => cast(&mut d, sample),
        }
        d
    }
}

fn heos(d: &mut Dashboard, media: &Media, track: bool) {
    d.rows[0].1 = shown(media.model.as_deref().unwrap_or_default()).into();
    if !track {
        return;
    }
    times(d, media);
    let id = media
        .source_id
        .map_or_else(|| "--".into(), |id| id.to_string());
    let kind = media.media_type.as_deref().unwrap_or_default();
    let title = media.title.as_deref().unwrap_or_default();
    let artist = media.artist.as_deref().unwrap_or_default();
    if !title.is_empty() {
        title.clone_into(&mut d.face.detail);
    }
    if d.face.settings.show_audio {
        d.face.audio = if artist.is_empty() { kind } else { artist }.into();
    }
    d.extra_rows = [
        row("Media type", shown(kind)),
        row("Source ID", id),
        row("Title", shown(title)),
        row("Artist", shown(artist)),
    ];
    if d.note.is_empty() {
        d.note = if d.face.progress.is_none() {
            "No timing reported"
        } else {
            "HEOS playback"
        }
        .into();
    }
}

fn cast(d: &mut Dashboard, sample: &Sample) {
    d.rows[0].1 = shown(sample.app()).into();
    d.rows[1].1 = flag(sample.active_input).into();
    d.rows[2].1 = flag(sample.hdmi_standby).into();
    if let Some(n) = sample.volume_level.filter(|n| (0.0..=1.0).contains(n)) {
        d.rows[3].1 = format!("{}%", (n * 100.).round());
    }
    let media = &sample.playback;
    if let Some(title) = &media.title {
        d.face.detail.clone_from(title);
    }
    let content = media.content_type.as_deref().unwrap_or_default();
    let codecs = media.codecs.as_deref().unwrap_or_default();
    let show_format = if content.starts_with("audio/") {
        d.face.settings.show_audio
    } else {
        d.face.settings.show_video
    };
    if show_format {
        d.face.audio = content.into();
        d.face.video = codecs.into();
    }
    d.note = "Cast session only".into();
    d.extra_rows = [
        row(
            "Stream",
            shown(media.stream_type.as_deref().unwrap_or_default()),
        ),
        row("Media type", shown(content)),
        row("Codecs", shown(codecs)),
        row("Player mute", flag(sample.muted)),
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_age_revokes_only_a_matching_session() {
        for age in ["null", "-1", "\"5\""] {
            let mut view = PlayerView::new(PlayerKind::Cast, 17);
            view.feed(b"{\"session\":17,\"cast_app_id\":\"current\"}\n", 100);
            let report = |session| format!("{{\"session\":{session},\"read_ms\":{age}}}\n");
            view.feed(report(16).as_bytes(), 110);
            assert_eq!(view.app(), "current");
            assert!(view.current(110).is_ok());
            view.feed(report(17).as_bytes(), 120);
            assert_eq!(view.app(), "");
            assert!(matches!(view.current(120), Err(e) if e.ends_with("unavailable")));
        }
    }
}
