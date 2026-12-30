use super::{
    Browser, Room,
    equipment::{Link, Sample},
};
use crate::{
    admin::{Answer, Problem},
    live::{Recorder, read_denon, reported_power},
    prelude::*,
};
use puck_policy::monitor::{CHANGES, Diagnostics, Event, Phase, Report};

#[derive(Default)]
pub struct Capture {
    monitor: Option<Link>,
    pub diagnostics: Diagnostics,
    window: Report,
    owner: String,
    compare: String,
    encoder: Recorder,
    samples: Vec<String>,
    changes: Vec<Json>,
    last: Json,
    last_at: u64,
}
impl Capture {
    pub fn active(&self) -> bool {
        !self.owner.is_empty()
    }
    pub fn owns(&self, browser: &str) -> bool {
        self.owner == browser
    }
    fn finished(&self) -> bool {
        self.window.phase == Phase::Finished
    }
    pub fn deadline(&self) -> u64 {
        if !self.active() {
            0
        } else if self.finished() {
            self.window.expires
        } else {
            self.window.until
        }
    }
    fn start(&mut self, user: &str, host: &str, compare: bool) {
        self.owner = user.into();
        self.compare = if compare { host.into() } else { String::new() };
        self.window = self.diagnostics.advance(now(), Event::Start { compare });
    }
    pub fn observe(&mut self, sample: &Sample, t: u64) {
        if !self.active() || self.finished() || sample.sampled == 0 {
            return;
        }
        self.tick(t);
        if !self.active() || self.finished() {
            return;
        }
        self.window = self.diagnostics.advance(
            t,
            Event::Receiver {
                sampled: sample.sampled,
                power: reported_power(&sample.value),
            },
        );
        if self.window.samples as usize > self.samples.len() {
            if self.samples.is_empty()
                && !self.compare.is_empty()
                && let Some(link) = &self.monitor
            {
                link.worker.configure(obj!("host"=>self.compare));
            }
            self.flush();
            let reading = read_denon(&sample.value);
            self.samples.push(self.encoder.line(
                reading.as_ref(),
                sample.sampled - self.window.origin,
                t - self.window.origin,
                true,
            ));
        }
        if self.finished() {
            self.stop_comparison();
        }
    }
    fn flush(&mut self) {
        if !self.compare.is_empty()
            && let Some(last) = self.samples.last_mut()
            && let Some(mut row) = Json::parse(last.as_bytes())
        {
            row["heos"] = Json::Array(mem::take(&mut self.changes));
            *last = row.to_string();
        }
    }
    pub fn tick(&mut self, t: u64) {
        if !self.active() {
            return;
        }
        if t >= self.window.expires {
            return self.discard();
        }
        if self.finished() {
            return;
        }
        if t >= self.window.until {
            return self.finish();
        }
        if self.compare.is_empty() || self.samples.is_empty() || self.window.changes >= CHANGES {
            return;
        }
        let Some(link) = &self.monitor else { return };
        let mut current = Sample::default();
        if !link.worker.read(&mut current).0 || current.sampled == 0 || current.value == self.last {
            return;
        }
        let before = self.window.changes;
        self.window = self.diagnostics.advance(
            now(),
            Event::Comparison {
                sampled: current.sampled,
            },
        );
        if self.window.phase == Phase::Idle {
            return self.discard();
        }
        if self.finished() {
            return self.stop_comparison();
        }
        if before == self.window.changes {
            return;
        }
        self.last = current.value;
        if self.window.changes == CHANGES {
            self.last = obj!("state"=>"LIMIT");
            link.worker.configure(Json::object());
        }
        self.last_at = current.sampled - self.window.origin;
        let mut event = self.last.clone();
        event.set("at_ms", self.last_at);
        self.changes.push(event);
    }
    fn stop_comparison(&mut self) {
        if !self.compare.is_empty()
            && let Some(link) = &self.monitor
        {
            link.worker.configure(Json::object());
        }
        self.flush();
    }
    pub fn finish(&mut self) {
        if !self.active() || self.finished() {
            return;
        }
        self.window = self.diagnostics.advance(now(), Event::Finish);
        self.stop_comparison();
        if self.window.phase == Phase::Idle {
            self.discard();
        }
    }
    pub fn discard(&mut self) {
        if !self.active() {
            return;
        }
        if !self.finished() {
            self.stop_comparison();
        }
        self.window = self.diagnostics.advance(now(), Event::Discard);
        self.samples.clear();
        self.changes.clear();
        self.encoder = Recorder::default();
        self.last = Json::Null;
        self.last_at = 0;
        self.owner.clear();
        self.compare.clear();
    }
    pub fn status(&self, user: &str) -> Json {
        if !self.active() {
            return Json::object();
        }
        if !self.owns(user) {
            return obj!("phase"=>"busy");
        }
        let phase = match (self.finished(), self.samples.is_empty()) {
            (true, true) => "empty",
            (true, false) => "ready",
            (false, true) => "waiting",
            (false, false) => "recording",
        };
        let mut view = json!({"phase":phase,"count":self.samples.len(),"seconds":self.window.until.saturating_sub(now()).div_ceil(1000)});
        if !self.compare.is_empty() {
            let mut last = self.last.clone();
            if !last.is_null() {
                last.set("at_ms", self.last_at);
            }
            view["heos"] = obj!("last"=>last);
        }
        view
    }
}
impl Room {
    pub(super) fn recording(&mut self, browser: &Browser, form: &Json) -> Answer {
        let action = form["action"].text();
        let c = &mut self.capture;
        if c.active() && !c.owns(&browser.id) {
            return Err(Problem::conflict("Another session is recording."));
        }
        match action {
            "start" | "start-heos" => {
                let denon = self
                    .devices
                    .get("denon")
                    .filter(|d| self.watch && d.linked() && !c.active())
                    .ok_or_else(|| {
                        Problem::conflict("Connect the receiver and discard any old reading first.")
                    })?;
                if action == "start-heos" && c.monitor.is_none() {
                    c.monitor = Some(Link::start("heos", self.settings.installed.model.clone())?);
                }
                c.start(
                    &browser.id,
                    denon.config["host"].text(),
                    action == "start-heos",
                );
                denon.worker.refresh();
            }
            _ if !c.active() => return Err(Problem::conflict("Start a recording first.")),
            "finish" => c.finish(),
            "discard" => c.discard(),
            "download" => {
                if !c.finished() || c.samples.is_empty() {
                    return Err(Problem::conflict("Finish recording first."));
                }
                return Ok(obj!("text"=>c.samples.join("\n")+"\n"));
            }
            _ => return Err("Unknown recording action.".into()),
        }
        Ok(c.status(&browser.id))
    }
}
