use super::*;
use puck_monitor::Match;

pub fn room_dashboard(
    poll: &Poll,
    player: &PlayerView,
    input: &str,
    now: u64,
    settings: Settings,
) -> Dashboard {
    let mut d = monitor(poll, now, settings);
    d.face.observer = "ROOM DIRECT".into();
    let Some(zone) = poll.current(now).filter(|z| z.view().can_read_signal()) else {
        return d;
    };
    let name = player.kind.name();
    d.note = format!("{name} input  /  {input}");
    let status = player.playback.check(poll, input, now);
    if status == Match::OtherInput {
        d.status = "Receiver only".into();
        return d;
    }
    let report = player.snapshot(now, settings);
    if !report.connected {
        d.status = report.status;
        d.note = "Denon still connected".into();
        d.face.warning = report.face.warning;
        return d;
    }
    match status {
        Match::Waiting => d.status = format!("Waiting for {name}"),
        Match::Inactive => {
            d.status = "Cast HDMI inactive".into();
            d.face.warning = true;
        }
        Match::Attached => {
            // Keep volume, signal and HDMI details with the receiver.
            player.playback.show(&mut d.face, now);
            match player.kind {
                PlayerKind::Heos => {
                    d.status = format!("HEOS  /  {}", report.status);
                    d.note = if report.face.detail.is_empty() {
                        report.note
                    } else {
                        report.face.detail
                    };
                    d.extra_rows = report.extra_rows;
                }
                PlayerKind::Disc => {
                    d.status = format!("Disc  /  {}", report.status);
                    if !report.face.notice.is_empty() {
                        d.note = "Elapsed time only".into();
                    }
                    d.extra_rows = report.rows;
                    d.extra_rows[0] = row("Sound mode", shown(&zone.mode));
                }
                PlayerKind::Cast => {
                    d.status = format!("Cast  /  {}", d.face.audio);
                    if !report.face.detail.is_empty() {
                        d.note = report.face.detail;
                    }
                    let [_, (_, kind), (_, codecs), _] = report.extra_rows;
                    d.extra_rows = [
                        row("Sound mode", shown(&zone.mode)),
                        row("Cast type", kind),
                        row("Cast codecs", codecs),
                        row("Cast app", shown(player.app())),
                    ];
                }
            }
        }
        _ => {
            d.status = if player.kind == PlayerKind::Cast {
                report.status
            } else {
                format!("{name}  /  {}", report.status)
            }
        }
    }
    d
}

pub struct RoomWatch {
    cast: String,
    disc: String,
    active: String,
    since: u64,
    session: u32,
    pub player: PlayerView,
}
impl RoomWatch {
    pub fn new(cast: &str, disc: &str) -> Result<Self> {
        if cast.is_empty() || disc.is_empty() || cast == disc {
            return Err("Choose different Denon inputs for Cast and disc.".into());
        }
        Ok(Self {
            cast: cast.into(),
            disc: disc.into(),
            active: String::new(),
            since: 0,
            session: 0,
            player: PlayerView::default(),
        })
    }
    pub fn session(&self) -> u32 {
        self.session
    }
    pub fn update(&mut self, poll: &Poll, now: u64) -> Option<String> {
        let input = match poll.current(now) {
            Some(z)
                if z.view().can_read_signal() && (z.input == self.cast || z.input == self.disc) =>
            {
                z.input.as_str()
            }
            _ => "",
        };
        if self.active == input && (input.is_empty() || self.since == poll.input_since()) {
            return None;
        }
        self.active = input.into();
        self.since = poll.input_since();
        self.session = self.session.wrapping_add(1).max(1);
        let kind = if input == self.disc {
            PlayerKind::Disc
        } else {
            PlayerKind::Cast
        };
        self.player = PlayerView::new(kind, self.session);
        let name = if input.is_empty() {
            "none"
        } else if kind == PlayerKind::Disc {
            "disc"
        } else {
            "cast"
        };
        Some(format!("{name} {}\n", self.session))
    }
    pub fn snapshot(&self, poll: &Poll, now: u64, settings: Settings) -> Dashboard {
        if !self.active.is_empty() {
            return room_dashboard(poll, &self.player, &self.active, now, settings);
        }
        let mut d = monitor(poll, now, settings);
        d.face.observer = "ROOM DIRECT".into();
        if poll
            .current(now)
            .is_some_and(|z| z.view().can_read_signal())
        {
            d.status = "Receiver only".into();
        }
        d
    }
}
pub struct RoomDemo {
    poll: Poll,
    watch: RoomWatch,
    next: u64,
}
impl Default for RoomDemo {
    fn default() -> Self {
        Self {
            poll: Poll::default(),
            watch: RoomWatch::new("MPLAY", "BD").unwrap(),
            next: 0,
        }
    }
}
impl RoomDemo {
    pub fn snapshot(&mut self, now: u64, settings: Settings) -> Dashboard {
        if now >= self.next {
            let phase = (now / 4000) % 6;
            let t = now % 24000;
            simulated_poll(&mut self.poll, now, phase == 2, false);
            self.watch.update(&self.poll, now);
            let track = match phase {
                2 => json!({"state":"PLAYING","position_ms":2632000+t,"duration_ms":6600000}),
                4 => {
                    json!({"state":"PLAYING","title":"Harbor camera","stream_type":"LIVE","content_type":"video/webm"})
                }
                _ => {
                    json!({"state":if phase==1{"PAUSED"}else{"PLAYING"},"title":"Mountain crossing","content_type":"video/mp4",
                    "codecs":"avc1, mp4a","rate":1,"position_ms":if phase==1{72000}else{68000+t},"duration_ms":160000})
                }
            };
            let mut sample = match phase {
                5 => json!({"unavailable":true}),
                2 => json!({"playback":track}),
                _ => json!({"cast_app_id":"Example","active_input":true,"playback":track}),
            };
            sample["session"] = self.watch.session().into();
            self.watch
                .player
                .feed(format!("{sample}\n").as_bytes(), now);
            self.next = now + 1000;
        }
        let mut d = self.watch.snapshot(&self.poll, now, settings);
        d.face.observer = "ROOM DEMO".into();
        d
    }
}
