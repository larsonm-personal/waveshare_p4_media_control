use super::*;
#[derive(Default)]
pub struct TvView {
    reports: Reports,
    latest: Json,
    sampled: u64,
    stopped: bool,
}
impl TvView {
    pub fn feed(&mut self, bytes: &[u8], now: u64) {
        for (t, v) in self.reports.feed(bytes, now) {
            self.latest = v;
            self.sampled = t;
        }
    }
    pub fn finish(&mut self) {
        self.stopped = true;
    }
    pub fn snapshot(&self, poll: &Poll, now: u64, settings: Settings) -> Dashboard {
        let mut d = monitor(poll, now, settings);
        d.face.observer = "TV + AVR DIRECT".into();
        d.rows[0].0 = "AVR power".into();
        if poll.current(now).is_none_or(|z| z.power != Power::Standby) {
            d.rows[1].0 = "AVR input".into();
        }
        d.hint = "Read only. Compare the TV source with the receiver input.".into();
        if !d.connected {
            d.face.audio.clone_from(&d.status);
            d.face.notice.clear();
        }
        let tv = &self.latest;
        let waiting = !self.stopped && tv.is_null();
        let expired = now.saturating_sub(self.sampled) >= 4000;
        let fresh = !self.stopped && tv.is_object() && !tv.contains("unavailable") && !expired;
        d.face.warning = !waiting && !fresh;
        if !fresh {
            d.status = if self.stopped {
                "LG reader stopped"
            } else if waiting {
                "Waiting for LG"
            } else if expired {
                "LG reading expired"
            } else {
                "LG unavailable"
            }
            .into();
            d.connected = false;
            d.note = "TV power unknown".into();
            d.face.media_format = "LG   --".into();
            d.extra_rows = [
                row("LG power", "--"),
                row("LG input", "--"),
                row("App ID", "--"),
                row("Sound out", "--"),
            ];
            return d;
        }
        let input = tv["input_id"].text();
        let title = tv["app_title"].text();
        let app = tv["app_id"].text();
        let power = tv["power"].text();
        let model = tv["model"].text();
        let source = [input, title, app, power]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or("--");
        d.face.media_format = format!("LG   {source}");
        d.status = if model.is_empty() {
            "LG TV".into()
        } else {
            format!("LG   {model}")
        };
        d.note = if input.is_empty() {
            title
        } else {
            tv["input_label"].text()
        }
        .into();
        d.extra_rows = [
            row("LG power", shown(power)),
            row("LG input", shown(input)),
            row("App ID", shown(app)),
            row("Sound out", shown(tv["sound_output"].text())),
        ];
        d
    }
}
#[derive(Default)]
pub struct TvDemo {
    poll: Poll,
    tv: TvView,
    next: u64,
}
impl TvDemo {
    pub fn snapshot(&mut self, now: u64, settings: Settings) -> Dashboard {
        if now >= self.next {
            let phase = (now / 4000) % 6;
            if phase == 5 {
                self.poll.failed("AVR unavailable", now);
            } else {
                simulated_poll(&mut self.poll, now, phase == 1, phase == 2);
            }
            let sample = match phase {
                2 => {
                    json!({"model":"Demo TV","power":"Active","sound_output":"external_arc","app_id":"app.movies","app_title":"Movies"})
                }
                3 => json!({"model":"Demo TV","power":"Active Standby"}),
                4 => json!({"unavailable":true}),
                _ => {
                    json!({"model":"Demo TV","power":"Active","sound_output":"external_arc","input_id":"HDMI3","input_label":"Receiver","app_id":"external.av"})
                }
            };
            self.tv.feed(format!("{sample}\n").as_bytes(), now);
            self.next = now + 1000;
        }
        let mut d = self.tv.snapshot(&self.poll, now, settings);
        d.face.observer = "TV + AVR DEMO".into();
        d
    }
}
