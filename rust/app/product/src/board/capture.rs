use super::{
    Browser, BrowserId, Room,
    equipment::{Endpoint, Link, Sample, Snapshot, Subscription},
};
use crate::prelude::*;
use player_clients::heos::{Gap, Report as HeosReport};
use puck_policy::monitor::{CHANGES, Diagnostics, Event, Phase, Report};
use puck_room::device::Recorder;
use puck_webmin::{Answer, Problem};

#[derive(Clone, Copy, PartialEq, Eq)]
enum HeosEvent {
    Reading(HeosReport),
    Limit,
}

impl HeosEvent {
    fn public(self, at: u64) -> Json {
        let mut event = match self {
            Self::Reading(Ok(p)) => {
                let mut r = json!({ "state": p.state });
                if p.matched {
                    r.set("media_revision", p.revision);
                }
                if let Some(v) = p.source {
                    r.set("source_id", v);
                }
                if let Some(v) = p.position {
                    r.set("position_ms", v);
                }
                if let Some(v) = p.duration {
                    r.set("duration_ms", v);
                }
                r
            }
            Self::Limit => json!({ "state": "LIMIT" }),
            Self::Reading(Err(gap)) => {
                let state = match gap {
                    Gap::Unavailable => "UNAVAILABLE",
                    Gap::NoMatch => "NO_MATCH",
                    Gap::DiscoveryTimeout => "LIST_TIMEOUT",
                    Gap::StateTimeout => "STATE_TIMEOUT",
                };
                json!({ "state": state })
            }
        };
        event.set("at_ms", at);
        event
    }
}

#[derive(Default)]
pub struct Capture {
    monitor: Option<Link>,
    pub diagnostics: Diagnostics,
    window: Report,
    owner: Option<BrowserId>,
    // A browser login can span multiple tabs and successive captures.
    // Keep the next ID across discard and expiry.
    id: u32,
    compare: String,
    route: Option<String>,
    encoder: Recorder,
    samples: Vec<String>,
    changes: Vec<Json>,
    last: Option<HeosEvent>,
    last_at: u64,
}
impl Capture {
    pub fn active(&self) -> bool {
        self.owner.is_some()
    }
    pub fn owns(&self, browser: BrowserId) -> bool {
        self.owner == Some(browser)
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
    fn start(&mut self, user: BrowserId, host: &str, compare: bool) {
        self.id = self.id.wrapping_add(1).max(1);
        self.owner = Some(user);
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
        let reading = sample.receiver().map(|r| r.reading.as_ref());
        if let Some(receiver) = reading
            && let Some(input) = &self.route
            && input != &receiver.zone.input
        {
            // Keep the Denon timeline independent. A comparison remains
            // tied to the input on which this recording started.
            self.stop_comparison();
        }
        self.window = self.diagnostics.advance(
            t,
            Event::Receiver {
                sampled: sample.sampled,
                power: reading.map_or(puck_room::Power::Unknown, |r| {
                    puck_room::on(r.zone.power == denon_client::Power::On)
                }),
            },
        );
        if self.window.samples as usize > self.samples.len() {
            if self.samples.is_empty()
                && !self.compare.is_empty()
                && let Some(link) = &self.monitor
            {
                self.route = reading.map(|r| r.zone.input.clone());
                link.worker.configure(Subscription::Heos {
                    host: self.compare.as_str().into(),
                    until: self.window.until,
                });
            }
            self.flush();
            // Use the receiver's completion time. The next poll can
            // start before the display task collects this sample.
            let at = if (sample.sampled..=t).contains(&sample.received) {
                sample.received
            } else {
                t
            };
            self.samples.push(self.encoder.line(
                sample.recorded_receiver().as_deref(),
                sample.sampled - self.window.origin,
                at - self.window.origin,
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
        if self.route.is_none() || self.window.changes >= CHANGES {
            return;
        }
        let Some(link) = &self.monitor else { return };
        let mut current = Sample::default();
        if !link.worker.read(&mut current).0 || current.sampled == 0 {
            return;
        }
        let event = match current.snapshot {
            Snapshot::Heos(progress) => HeosEvent::Reading(progress),
            _ => return,
        };
        if self.last == Some(event) {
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
        let event = if self.window.changes == CHANGES {
            link.worker.configure(Subscription::Offline);
            HeosEvent::Limit
        } else {
            event
        };
        self.last = Some(event);
        self.last_at = current.sampled - self.window.origin;
        self.changes.push(event.public(self.last_at));
    }
    fn stop_comparison(&mut self) {
        if self.route.take().is_some()
            && let Some(link) = &self.monitor
        {
            link.worker.configure(Subscription::Offline);
        }
        // A route change stops HEOS before observe() appends the next
        // Denon sample. That append owns the flush of the previous row.
        // Flushing here as well would replace its events with an empty list.
        if self.finished() {
            self.flush();
        }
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
        self.last = None;
        self.last_at = 0;
        self.owner = None;
        self.compare.clear();
    }
    pub fn status(&self, user: BrowserId) -> Json {
        if !self.active() {
            return Json::object();
        }
        if !self.owns(user) {
            return json!({ "phase": "busy" });
        }
        let phase = match (self.finished(), self.samples.is_empty()) {
            (true, true) => "empty",
            (true, false) => "ready",
            (false, true) => "waiting",
            (false, false) => "recording",
        };
        let mut view = json!({"id":self.id,"phase":phase,"count":self.samples.len(),"seconds":self.window.until.saturating_sub(now()).div_ceil(1000)});
        if !self.compare.is_empty() {
            let last = self.last.map(|e| e.public(self.last_at));
            let health = if self.finished() || self.route.is_none() && !self.samples.is_empty() {
                "ended"
            } else {
                match self.last {
                    None => "waiting",
                    Some(HeosEvent::Limit) => "ended",
                    Some(HeosEvent::Reading(Err(_))) => "unavailable",
                    Some(HeosEvent::Reading(Ok(_))) => "observing",
                }
            };
            view["heos"] = json!({ "last": last, "active": self.route.is_some() && health != "ended", "health":health });
        }
        view
    }
}
impl Room {
    pub(super) fn recording(&mut self, browser: &Browser, form: &Json) -> Answer {
        let action = form["action"].text();
        let c = &mut self.capture;
        c.tick(now());
        if c.active() && !c.owns(browser.id) {
            return Err(Problem::conflict("Another session is recording."));
        }
        match action {
            "start" | "start-heos" => {
                let denon = self
                    .devices
                    .get(Endpoint::Denon)
                    .filter(|d| self.watch && d.linked() && !c.active())
                    .ok_or_else(|| {
                        Problem::conflict("Connect the receiver and discard any old reading first.")
                    })?;
                if action == "start-heos" && c.monitor.is_none() {
                    c.monitor = Some(Link::heos()?);
                }
                c.start(
                    browser.id,
                    denon.subscription.address(),
                    action == "start-heos",
                );
                denon.worker.refresh();
            }
            _ if !c.active() => return Err(Problem::conflict("Start a recording first.")),
            _ if form["id"].as_u64() != Some(u64::from(c.id)) => {
                return Err(Problem::conflict(
                    "Recording changed. Check the current reading.",
                ));
            }
            "finish" => c.finish(),
            "discard" => c.discard(),
            "download" => {
                if !c.finished() || c.samples.is_empty() {
                    return Err(Problem::conflict("Finish recording first."));
                }
                let mut text = c.samples.join("\n");
                text.push('\n');
                let mut download = Json::object();
                download.set("id", c.id);
                download.set("text", text);
                return Ok(download);
            }
            _ => return Err("Unknown recording action.".into()),
        }
        Ok(c.status(browser.id))
    }
}
