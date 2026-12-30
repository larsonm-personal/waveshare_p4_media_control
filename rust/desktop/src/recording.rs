//! Receiver traces contain public, aliased telemetry. Replay uses the same
//! expiry and source-change rules as the connected reader.
use super::*;
use media_clients::denon::{Power, Reading, Zone};
use puck_product::{
    live::{self, Recorder},
    receiver::Poll,
};
use std::{
    fs::File,
    io::{BufRead, Write},
    path::Path,
};

pub struct Recording {
    out: Option<File>,
    encoder: Recorder,
    count: usize,
}
impl Recording {
    pub fn new(file: &Path) -> Result<Self> {
        let out = File::create_new(file).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "Choose a new file for this recording."
            } else {
                "Cannot open the Denon recording for writing."
            }
        })?;
        Ok(Self {
            out: Some(out),
            encoder: Recorder::default(),
            count: 0,
        })
    }
    pub fn append(&mut self, value: Option<&Reading>, start: u64, at: u64) {
        if let Some(out) = &mut self.out {
            let line = self.encoder.line(value, start, at, false);
            if writeln!(out, "{line}").and_then(|_| out.flush()).is_ok() {
                self.count += 1;
            } else {
                self.out = None;
            }
        }
    }
    pub fn label(&self, d: &mut Dashboard) {
        if self.out.is_some() {
            d.face.observer = "DENON RECORD".into();
            d.hint = format!("Recording  /  Readings  {}  /  Close to finish", self.count);
        } else {
            d.face.observer = "LOG STOPPED".into();
            d.hint = "Recording stopped. Receiver monitoring continues.".into();
        }
    }
}
#[derive(Deserialize)]
struct Event {
    at_ms: u64,
    read_ms: u64,
    zone: Option<Sample>,
    signal: Option<Json>,
    #[serde(default)]
    unavailable: bool,
    #[serde(default)]
    combined: bool,
}
#[derive(Deserialize)]
struct Sample {
    on: bool,
    #[serde(default)]
    input: String,
    db: Option<f64>,
    muted: Option<bool>,
    #[serde(default)]
    mode: String,
}
impl Event {
    fn record(self, poll: &mut Poll, previous: u64) -> Option<Frame> {
        let at = self.at_ms;
        let start = at.checked_sub(self.read_ms)?;
        if start < previous {
            return None;
        }
        if self.unavailable {
            poll.failed("Receiver unavailable", at);
        } else {
            let z = self.zone?;
            let zone = Zone {
                power: if z.on { Power::On } else { Power::Standby },
                input: z.input,
                mode: z.mode,
                db: z.db,
                muted: z.muted,
            };
            let signal = if zone.view().can_read_signal() {
                self.signal
                    .as_ref()
                    .map(live::read_signal)
                    .transpose()
                    .ok()?
            } else {
                None
            };
            poll.record(Reading { zone, signal }, start, at, !self.combined);
        }
        Some(Frame {
            at,
            read_ms: self.read_ms,
            poll: poll.clone(),
        })
    }
}
pub struct Frame {
    pub at: u64,
    pub read_ms: u64,
    pub poll: Poll,
}
impl Frame {
    pub fn public(&self) -> Json {
        let denon = match self.poll.reading(self.at) {
            Some(r) => {
                let mut value = live::public_reading(&r);
                // Only recorded signal samples include compression limits.
                if r.signal.is_none()
                    && let Some(fields) = value.as_object_mut()
                {
                    fields.remove("compression_limit");
                }
                value
            }
            None if self.poll.unavailable(self.at) == "Reading expired" => json!({"stale":true}),
            None => json!({"error":"Receiver unavailable"}),
        };
        json!({"at_ms":self.at,"read_ms":self.read_ms,"denon":denon})
    }
}
pub struct Replay {
    frames: Vec<Frame>,
    next: usize,
    position: u64,
    last: u64,
    paused: bool,
}
impl Replay {
    pub fn read(input: impl BufRead) -> Result<Self> {
        let mut frames = Vec::new();
        let mut poll = Poll::default();
        let mut previous = 0;
        for (i, line) in input.lines().enumerate() {
            let parse = || {
                let event = serde_json::from_str::<Event>(&line.ok()?).ok()?;
                event.record(&mut poll, previous)
            };
            let frame =
                parse().ok_or_else(|| format!("Invalid Denon recording at line {}", i + 1))?;
            previous = frame.at;
            frames.push(frame);
        }
        if frames.is_empty() {
            return Err("Empty or unreadable Denon recording.".into());
        }
        Ok(Self {
            frames,
            next: 0,
            position: 0,
            last: 0,
            paused: false,
        })
    }
    pub fn samples(&self) -> &[Frame] {
        &self.frames
    }
    fn advance(&mut self, t: u64) {
        if !self.paused {
            self.position = self
                .position
                .saturating_add(t.saturating_sub(self.last))
                .min(self.frames.last().unwrap().at);
        }
        self.last = t;
        while self.next < self.frames.len() && self.frames[self.next].at <= self.position {
            self.next += 1;
        }
    }
    pub fn restart(&mut self, t: u64) {
        self.position = 0;
        self.next = 0;
        self.last = t;
        self.paused = false;
    }
    pub fn toggle(&mut self, t: u64) {
        self.advance(t);
        if self.next == self.frames.len() {
            self.restart(t);
        } else {
            self.paused = !self.paused;
        }
    }
    pub fn step(&mut self, delta: i32, t: u64) {
        self.advance(t);
        self.next = self
            .next
            .saturating_add_signed(delta as isize)
            .clamp(1, self.frames.len());
        self.position = self.frames[self.next - 1].at;
        self.paused = true;
    }
    pub fn snapshot(&mut self, t: u64, settings: Settings) -> Dashboard {
        self.advance(t);
        let mut d = if self.next == 0 {
            views::idle("Connecting", settings)
        } else {
            views::monitor(&self.frames[self.next - 1].poll, self.position, settings)
        };
        d.face.observer = "DENON REPLAY".into();
        let done = self.next == self.frames.len();
        if d.connected {
            d.status = if done {
                "Replay complete"
            } else if self.paused {
                "Paused"
            } else {
                "Replaying"
            }
            .into();
            if self.frames[self.next - 1]
                .poll
                .current(self.position)
                .is_some_and(|z| z.power == Power::On)
                && d.face.video.is_empty()
            {
                d.note = "Recorded main zone".into();
            }
        } else if self.next == 0 {
            d.note = "Waiting for first reading".into();
            d.status = "Replay ready".into();
        } else {
            d.note = "Offline  /  No valid reading".into();
        }
        if d.extra_rows[0].0.is_empty() {
            d.extra_rows = [
                row("Network", "Offline"),
                row("Wheel", "Step one read"),
                row("Left / Right", "Previous / Next"),
                row("Home", "Restart replay"),
            ];
        }
        let action = if done {
            "restart"
        } else if self.paused {
            "play"
        } else {
            "pause"
        };
        d.hint = format!(
            "{}.{:03} s   /   {} of {}   /   Space {action}   /   Wheel to step",
            self.position / 1000,
            self.position % 1000,
            self.next,
            self.frames.len()
        );
        d
    }
}
