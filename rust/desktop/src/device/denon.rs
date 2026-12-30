//! A local main zone with delayed confirmations and optional lost replies.
//! There is no connection or command writer in this mode.
use super::super::*;
use media_clients::denon::{Command, Compression, DynamicVolume, Input, Power, SoundMode};
use puck_policy::{
    model::{Power as Panel, Screen, db_text},
    rehearsal::{self, Display, Encoder, Event, Level, TIMEOUT_MS},
};
use puck_product::room::Log;

const CEILING: i32 = -60; // Half dB.
const REPLY_MS: u64 = 300;
fn db(value: i32) -> f64 {
    f64::from(value) / 2.0
}
#[derive(Clone, Copy)]
struct Options {
    input: Input,
    mode: SoundMode,
    compression: Compression,
    dynamic: DynamicVolume,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            input: Input::MediaPlayer,
            mode: SoundMode::Automatic,
            compression: Compression::Off,
            dynamic: DynamicVolume::Off,
        }
    }
}
impl Options {
    fn next(self, tool: Tool) -> Option<Command> {
        fn next<T: Copy + PartialEq>(all: &[T], value: T) -> T {
            let i = all.iter().position(|item| *item == value).unwrap();
            all[(i + 1) % all.len()]
        }
        Some(match tool {
            Tool::Input => Command::Input(next(Input::ALL, self.input)),
            Tool::Sound => Command::SoundMode(next(SoundMode::ALL, self.mode)),
            Tool::Compression => Command::Compression(next(Compression::ALL, self.compression)),
            Tool::DynamicVolume => Command::DynamicVolume(next(DynamicVolume::ALL, self.dynamic)),
            _ => return None,
        })
    }
}
struct Pending {
    sent: u64,
    lost: bool,
}
pub struct Model {
    pub log: Log,
    panel: Panel,
    encoder: Encoder,
    dial: Display,
    receiver: Level,
    actual: Options,
    reported: Options,
    reply: Option<Pending>,
    online: bool,
    indicators: DialIndicators,
    message: &'static str,
    pub last_path: String,
    note: String,
}
impl Default for Model {
    fn default() -> Self {
        let mut s = Self {
            log: Log::default(),
            panel: Panel::default(),
            encoder: Encoder::default(),
            dial: Display::default(),
            receiver: Level {
                half_db: -90,
                muted: false,
            },
            actual: Options::default(),
            reported: Options::default(),
            reply: None,
            online: true,
            indicators: DialIndicators {
                powered: true,
                ..Default::default()
            },
            message: "Ready",
            last_path: String::new(),
            note: "Turn the dial or tap mute".into(),
        };
        s.adjust(
            Event::Select {
                floor: -160,
                ceiling: CEILING,
            },
            0,
        );
        s.adjust(Event::Poll(Some(s.receiver)), 0);
        s.log
            .line(0, "Denon HTTP model ready. Volume changes are batched.");
        s
    }
}
impl Model {
    fn adjust(&mut self, event: Event, now: u64) {
        self.dial = self
            .encoder
            .update(event, now)
            .expect("valid main-zone range");
    }
    fn wait(&mut self, now: u64) -> bool {
        let lost = std::mem::take(&mut self.indicators.drop_next);
        self.reply = Some(Pending { sent: now, lost });
        lost
    }
    fn clear(&mut self, now: u64) {
        self.adjust(Event::Clear, now);
        self.reply = None;
        self.indicators.drop_next = false;
        self.message = if self.online {
            "Reading state"
        } else {
            "Disconnected"
        };
        self.note = "Pending turns cleared".into();
    }
    fn enabled(&self) -> bool {
        self.online && self.indicators.powered
    }
    fn idle(&self) -> bool {
        self.reply.is_none() && !self.dial.pending
    }
    fn dark(&self) -> bool {
        self.panel.screen == Screen::Dark
    }
    pub fn turn(&mut self, steps: i32, now: u64) {
        let waking = self.dark();
        if steps == 0
            || !self.panel.accept(now, Key::None, true)
            || !self.enabled()
            || waking && self.reply.is_some()
        {
            return;
        }
        self.adjust(Event::Turn { steps, waking }, now);
        let d = self.dial;
        if waking {
            if d.accepted {
                self.message = if self.wait(now) {
                    "Read lost"
                } else {
                    "Checking level"
                };
                self.log.line(now, "Checking Denon volume after wake");
                self.note = "No volume request sent yet".into();
            }
        } else if d.wake.is_none() {
            if d.accepted && !d.waiting {
                if d.target.map(|v| v.half_db) == d.confirmed.map(|v| v.half_db) {
                    self.message = "No change";
                    self.note = "Opposite turns cancelled".into();
                } else {
                    self.message = "Collecting turns";
                    self.note = "One request per batch".into();
                }
            } else if !d.accepted && d.confirmed.is_some() {
                self.message = "Limit reached";
                self.note = "Excess steps discarded".into();
            }
        }
    }
    pub fn press(&mut self, key: Key, now: u64) {
        let dark = self.dark();
        if !self.panel.accept(now, key, false) {
            if dark && self.idle() {
                self.adjust(Event::Clear, now);
            }
            return;
        }
        match key {
            Key::ScreenOff => self.panel.screen = Screen::Dark,
            Key::Mute if self.dial.target.is_some() => self.adjust(Event::Toggle, now),
            _ => (),
        }
    }
    pub fn tool(&mut self, tool: Tool, now: u64) {
        match tool {
            Tool::Remote if self.indicators.powered => {
                // A remote report supersedes a pending reply, even at the same level.
                self.receiver.half_db = (self.receiver.half_db - 4).max(-160);
                self.log.line(
                    now,
                    format!(
                        "Remote changed Denon volume to {} dB",
                        db_text(db(self.receiver.half_db))
                    ),
                );
                if self.dark() && self.idle() {
                    return;
                }
                self.clear(now);
                if self.online {
                    self.message = "Remote override";
                }
            }
            Tool::Standby if self.online => {
                let on = !self.indicators.powered;
                self.indicators.powered = on;
                self.encode(Command::Power(if on { Power::On } else { Power::Standby }));
                self.log.line(
                    now,
                    if on {
                        "Sent Denon power on via HTTP model"
                    } else {
                        "Sent Denon standby via HTTP model"
                    },
                );
                self.clear(now);
            }
            Tool::Link => {
                self.online = !self.online;
                self.log.line(
                    now,
                    if self.online {
                        "Denon link restored"
                    } else {
                        "Denon disconnected. Cleared pending requests."
                    },
                );
                self.clear(now);
            }
            Tool::Loss if self.enabled() => self.indicators.drop_next = !self.indicators.drop_next,
            _ => {
                if tool == Tool::Input && self.dial.wake.is_some() {
                    self.clear(now);
                }
                if self.enabled()
                    && self.reply.is_none()
                    && let Some(command) = self.actual.next(tool)
                {
                    if tool == Tool::Input {
                        self.adjust(Event::Clear, now);
                    }
                    self.apply(command, now);
                }
            }
        }
    }
    fn encode(&mut self, command: Command) -> bool {
        let mut buf = [0; 192];
        let Some(path) = command.path(&mut buf) else {
            return false;
        };
        self.last_path = path.into();
        self.indicators.requests += 1;
        true
    }
    fn apply(&mut self, command: Command, now: u64) {
        if !self.encode(command) {
            self.clear(now);
            self.message = "Invalid request";
            return;
        }
        self.note = match command {
            Command::SetVolume(level) => {
                self.log
                    .volume(now, db(self.receiver.half_db), level, "HTTP model");
                self.receiver.half_db = (level * 2.) as i32;
                format!("Set volume to {} dB", db_text(level))
            }
            Command::SetMute(muted) => {
                self.log.mute(now, muted, "HTTP model");
                self.receiver.muted = muted;
                if muted { "Set mute on" } else { "Set mute off" }.into()
            }
            Command::Input(input) => {
                self.actual.input = input;
                format!("Input   /   {}", input.label())
            }
            Command::SoundMode(mode) => {
                self.actual.mode = mode;
                format!("Sound mode   /   {}", mode.label())
            }
            Command::Compression(c) => {
                self.actual.compression = c;
                format!("Compression   /   {}", c.label())
            }
            Command::DynamicVolume(d) => {
                self.actual.dynamic = d;
                format!("Dynamic Volume   /   {}", d.label())
            }
            _ => unreachable!("not available in dial model"),
        };
        if !matches!(command, Command::SetVolume(_) | Command::SetMute(_)) {
            self.log
                .line(now, format!("Sent Denon {} via HTTP model", self.note));
        }
        self.message = if self.wait(now) {
            "Reply lost"
        } else {
            "Awaiting receiver"
        };
    }
    pub fn update(&mut self, now: u64) -> bool {
        if !self.enabled() || self.dark() && self.idle() {
            return false;
        }
        let mut changed = false;
        if let Some(pending) = &self.reply {
            let checking = self.dial.wake.is_some();
            let elapsed = now.saturating_sub(pending.sent);
            if elapsed >= TIMEOUT_MS {
                self.clear(now);
                self.message = if checking {
                    "Turn expired"
                } else {
                    "Timed out"
                };
                self.note = if checking {
                    "No volume request sent"
                } else {
                    "Refreshing without retry"
                }
                .into();
                self.log.line(
                    now,
                    format!("Denon timed out after {TIMEOUT_MS} ms. {}", self.note),
                );
                return true;
            }
            if pending.lost || elapsed < REPLY_MS {
                return false;
            }
            self.reply = None;
            self.message = if checking {
                "Level checked"
            } else {
                "Confirmed"
            };
            self.log.line(
                now,
                if checking {
                    "Denon level checked"
                } else {
                    "Denon confirmed the change"
                },
            );
            if checking {
                self.note = "No volume change".into();
            }
            changed = true;
        }
        let recovering = self.dial.confirmed.is_none();
        self.reported = self.actual;
        self.adjust(Event::Poll(Some(self.receiver)), now);
        if recovering && self.dial.confirmed.is_some() {
            changed = true;
            match self.message {
                "Reading state" => self.message = "Reconnected",
                "Timed out" => {
                    self.message = "Recovered";
                    self.note = "Reply lost, refreshed without retry".into();
                }
                _ => (),
            }
        }
        if let Some(change) = self.dial.change {
            let cmd = match change {
                rehearsal::Command::Volume(v) => Command::SetVolume(db(v)),
                rehearsal::Command::Mute(m) => Command::SetMute(m),
            };
            self.apply(cmd, now);
            changed = true;
        }
        changed
    }
    pub fn snapshot(&self) -> Dashboard {
        let mut d = Dashboard {
            connected: self.online,
            dial_demo: Some(self.indicators.clone()),
            ..Default::default()
        };
        let f = &mut d.face;
        f.screen = self.panel.screen;
        f.volume_only = true;
        let reported = self.reported;
        let seen = self.dial.confirmed;
        f.source = if self.enabled() {
            reported.input.label()
        } else {
            "Main zone"
        }
        .into();
        f.controls.volume = seen.is_some();
        if let Some(v) = seen {
            f.show_db(db(v.half_db));
            f.muted = v.muted;
        }
        f.audio = if !self.online {
            "Offline"
        } else if !self.indicators.powered {
            "Standby"
        } else if self.dial.wake.is_some() {
            "Reading level"
        } else if !self.idle() {
            "Pending"
        } else if seen.is_none() {
            "Refreshing"
        } else {
            reported.mode.label()
        }
        .into();
        if let Some(delta) = self.dial.wake {
            f.detail = if delta == 0 {
                "Turn cancelled".to_owned()
            } else {
                format!(
                    "Turn  {}{} dB",
                    if delta > 0 { "+" } else { "" },
                    db_text(db(delta))
                )
            };
            d.hint = "Keep turning to adjust. A missing reading cancels the change.".into();
        } else if self.dial.pending
            && let Some(v) = self.dial.target
        {
            f.detail = format!("Target  {} dB", db_text(db(v.half_db)));
        } else if seen.is_some() {
            f.detail = format!("Limit  {} dB", db_text(db(CEILING)));
        }
        let show = |v: &'static str| {
            if self.enabled() { v } else { "--" }
        };
        d.rows = [
            row("Input", show(reported.input.label())),
            row("Sound mode", show(reported.mode.label())),
            row("Compression", show(reported.compression.label())),
            row("Dynamic Vol", show(reported.dynamic.label())),
        ];
        d.status = if self.dark() {
            "Screen off"
        } else if !self.online {
            "Disconnected"
        } else if !self.indicators.powered {
            "Standby"
        } else {
            self.message
        }
        .into();
        d.note = if self.indicators.drop_next {
            "Next response will be lost"
        } else if self.dark() {
            "Turn to adjust or tap to wake"
        } else {
            &self.note
        }
        .into();
        d
    }
}
