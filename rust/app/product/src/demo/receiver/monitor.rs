use super::*;
use crate::receiver::loopback::monitor::{HELD, Scene, serve};
use denon_client::{Power, Reading, Zone};
use puck_monitor::{Match, Monitor};
use std::sync::atomic::Ordering;
fn read(client: &mut Receiver, details: Option<Zone>) -> Option<Reading> {
    match details {
        Some(zone) => client.details(&zone),
        None => Some(Reading {
            zone: client.read_zone()?,
            signal: None,
        }),
    }
}
fn zone_text(z: Option<&Zone>) -> String {
    let Some(z) = z else {
        return "Denon unavailable".into();
    };
    if z.power == Power::Standby {
        return "Denon standby".into();
    }
    let mut line = format!("Denon on, {}", z.input);
    if let Some(db) = z.db {
        line.push_str(&format!(", {db:.1} dB"));
    }
    if let Some(mute) = z.muted {
        line.push_str(if mute { ", muted" } else { ", unmuted" });
    }
    line
}
fn signal_text(r: &Reading) -> String {
    if !r.zone.view().can_read_signal() {
        return String::new();
    }
    let Some(s) = &r.signal else {
        return "Denon signal unavailable".into();
    };
    let mut text = format!("Denon signal {}", s.codec);
    for (prefix, value) in [
        (" ", &s.sample_rate),
        (", HDMI in ", &s.hdmi_in),
        (", out ", &s.hdmi_out),
    ] {
        if !value.is_empty() {
            text.push_str(prefix);
            text.push_str(value);
        }
    }
    text
}

pub struct ReadOnly {
    dial: Monitor,
    worker: Loopback<Scene, Option<Zone>, Option<Reading>>,
    log: Log,
    queued: Option<Scene>,
    signal: bool,
    previous: String,
    details: String,
}
impl ReadOnly {
    pub fn new() -> Result<Self> {
        println!("Read-only Denon loopback. No radio or live equipment.");
        let mut dial = Monitor::new(now(), puck_config::files::factory_face());
        dial.power.allow_sleep = false;
        Ok(Self {
            dial,
            worker: Loopback::open(serve, read, || Doorbell.signal())?,
            log: Log::default(),
            queued: Some(Scene::Disc),
            signal: false,
            previous: String::new(),
            details: String::new(),
        })
    }
}
impl Dial for ReadOnly {
    fn face(&self) -> &Face {
        &self.dial.face
    }
    fn press(&mut self, k: Key, t: u64) {
        self.dial.press(k, t);
    }
    fn turn(&mut self, steps: i32, t: u64) -> bool {
        self.dial.turn(steps, t)
    }
    fn scroll(&mut self, pixels: i32, t: u64) {
        self.dial.scroll(pixels, t);
    }
}
impl Exercise for ReadOnly {
    fn poll(&mut self, line: Option<&str>, t: u64) -> bool {
        let d = &mut self.dial;
        let had = d.attached();
        let mut dirty = d.tick(t);
        if had && !d.attached() {
            self.log.line(
                t,
                if d.poll.current(t).is_some() {
                    "Player report expired"
                } else {
                    "Receiver reading expired"
                },
            );
        }
        if let Some(line) = line {
            if let Some(scene) = Scene::parse(line) {
                self.queued = Some(scene);
            } else if let Some((input, label, p)) = fixture::player(line, t) {
                let suffix = match d.observe(input, p, t) {
                    Match::OtherInput => " ignored. Check receiver input",
                    Match::Waiting => " ignored. Waiting for a fresh report",
                    _ => "",
                };
                self.log.line(t, format!("{label} on {input}{suffix}"));
                dirty = true;
            }
        }
        if HELD.swap(false, Ordering::AcqRel) {
            self.log.line(
                t,
                if self.signal {
                    "Signal reply held"
                } else {
                    "Main zone reply held"
                },
            );
        }
        if let Ok(response) = self.worker.receive.try_recv() {
            let details = response
                .as_ref()
                .filter(|_| self.signal)
                .map(signal_text)
                .unwrap_or_default();
            d.finish(response, t, true);
            let zone = d.poll.current(t);
            let current = zone_text(zone);
            if self.previous != current {
                self.log.line(t, &current);
                self.previous = current;
            }
            if zone.is_some() && !details.is_empty() && self.details != details {
                self.log.line(t, &details);
                self.details = details;
            }
            dirty = true;
        }
        if d.pending() {
            return dirty;
        }
        if let Some(scene) = self.queued.take() {
            self.log.line(t, "Reading Denon main zone over HTTP");
            self.previous.clear();
            self.details.clear();
            d.poll.refresh();
            *self.worker.server.lock().unwrap() = scene;
        }
        if d.poll.due(t) {
            let zone = d.poll.details().cloned();
            self.signal = zone.is_some();
            d.begin(t);
            self.worker.send.send(zone).expect("receiver offline");
        }
        dirty
    }
    fn report(&mut self) {
        report(&mut self.log);
    }
}
