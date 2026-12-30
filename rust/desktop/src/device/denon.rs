//! A local main zone with delayed confirmations and optional lost replies.
//! There is no connection or command writer in this mode.
mod view;
use super::super::*;
use denon_client::{Command, Compression, DynamicVolume, Input, Power, SoundMode};
use puck_dial::model::{Power as Panel, Screen, db_text};
use puck_room::Log;
use puck_sim::rehearsal::{self, Display, Encoder, Event, Level, TIMEOUT_MS};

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Activity {
    Ready,
    Reading,
    Remote,
    Wake { lost: bool },
    Cancelled,
    Collecting,
    Limit,
    Invalid,
    Sent { lost: bool },
    TurnExpired,
    TimedOut,
    LevelChecked,
    Confirmed,
    Reconnected,
    Recovered,
}

impl Activity {
    fn refreshed(self) -> Self {
        match self {
            Self::Reading => Self::Reconnected,
            Self::TimedOut => Self::Recovered,
            other => other,
        }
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
    activity: Activity,
    pub last_path: String,
    last_change: String,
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
            activity: Activity::Ready,
            last_path: String::new(),
            last_change: String::new(),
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
        self.activity = Activity::Reading;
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
                self.activity = Activity::Wake {
                    lost: self.wait(now),
                };
                self.log.line(now, "Checking Denon volume after wake");
            }
        } else if d.wake.is_none() {
            if d.accepted && !d.waiting {
                self.activity = if d.target.map(|v| v.half_db) == d.confirmed.map(|v| v.half_db) {
                    Activity::Cancelled
                } else {
                    Activity::Collecting
                };
            } else if !d.accepted && d.confirmed.is_some() {
                self.activity = Activity::Limit;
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
                    self.activity = Activity::Remote;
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
        path.clone_into(&mut self.last_path);
        self.indicators.requests += 1;
        true
    }
    fn apply(&mut self, command: Command, now: u64) {
        if !self.encode(command) {
            self.clear(now);
            self.activity = Activity::Invalid;
            return;
        }
        self.last_change = match command {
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
            self.log.line(
                now,
                format!("Sent Denon {} via HTTP model", self.last_change),
            );
        }
        self.activity = Activity::Sent {
            lost: self.wait(now),
        };
    }
    fn expire(&mut self, now: u64) {
        let checking = self.dial.wake.is_some();
        self.clear(now);
        self.activity = if checking {
            Activity::TurnExpired
        } else {
            Activity::TimedOut
        };
        let reason = if checking {
            "No volume request sent"
        } else {
            "Refreshing without retry"
        };
        self.log.line(
            now,
            format!("Denon timed out after {TIMEOUT_MS} ms. {reason}"),
        );
    }
    fn confirm(&mut self, now: u64) {
        self.reply = None;
        if self.dial.wake.is_some() {
            self.activity = Activity::LevelChecked;
            self.log.line(now, "Denon level checked");
        } else {
            self.activity = Activity::Confirmed;
            self.log.line(now, "Denon confirmed the change");
        }
    }
    pub fn update(&mut self, now: u64) -> bool {
        if !self.enabled() || self.dark() && self.idle() {
            return false;
        }
        let mut changed = false;
        if let Some(pending) = &self.reply {
            let elapsed = now.saturating_sub(pending.sent);
            if elapsed >= TIMEOUT_MS {
                self.expire(now);
                return true;
            }
            if pending.lost || elapsed < REPLY_MS {
                return false;
            }
            self.confirm(now);
            changed = true;
        }

        let recovering = self.dial.confirmed.is_none();
        self.reported = self.actual;
        self.adjust(Event::Poll(Some(self.receiver)), now);
        if recovering && self.dial.confirmed.is_some() {
            changed = true;
            self.activity = self.activity.refreshed();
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
}
