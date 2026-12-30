//! A remote can only send a button from the presented feed revision.
//! When linked to a receiver it also needs a *new* input observation.
use super::*;
use puck_policy::model::{Scene, View};
use puck_product::room::Log;

fn button(key: Key) -> Option<(&'static str, &'static str, bool)> {
    use Key::*;
    Some(match key {
        NavUp => ("up", "Up", false),
        NavDown => ("down", "Down", false),
        NavLeft => ("left", "Left", false),
        NavRight => ("right", "Right", false),
        Select => ("select", "OK", false),
        Back => ("back", "Back", false),
        Home => ("home", "Home", false),
        Play => ("toggle", "Play / Pause", true),
        Previous => ("previous", "Previous", true),
        Next => ("next", "Next", true),
        _ => return Option::None,
    })
}
fn navigate(tv: &mut DemoTv, key: Key) {
    use Key::*;
    match key {
        Home | Back => {
            tv.opened = false;
            tv.playing = false;
        }
        NavUp if !tv.opened => tv.focus &= 1,
        NavDown if !tv.opened => tv.focus |= 2,
        NavLeft if !tv.opened => tv.focus &= 2,
        NavRight if !tv.opened => tv.focus |= 1,
        Select if !tv.opened => {
            tv.opened = true;
            tv.playing = true;
            tv.clip = 1;
        }
        NavLeft | Previous => tv.clip = (tv.clip - 1).max(1),
        NavRight | Next => tv.clip += 1,
        Select | Play => tv.playing = !tv.playing,
        _ => {}
    }
}
#[derive(Default)]
enum Pending {
    #[default]
    Idle,
    Input(String),
    Client,
}

#[derive(Default)]
pub struct ShieldRemote {
    pub log: Log,
    demo: Option<DemoTv>,
    required: String,
    current: String,
    standby: bool,
    pending: Pending,
    shown: Option<u32>,
    reports: Reports,
    feedback: String,
    report: Json,
    received: u64,
    pressed: u64,
    last: Key,
    closed: bool,
}
impl ShieldRemote {
    pub fn new(simulated: bool, input: &str) -> Self {
        let mut remote = Self::default();
        if simulated {
            remote.log.line(0, "Shield keypad model ready");
            remote.demo = Some(DemoTv::default());
            remote.required = "MPLAY".into();
            remote.current.clone_from(&remote.required);
        } else {
            remote.log.line(0, "Waiting for Android TV client");
            remote.required = input.into();
        }
        remote
    }
    pub fn demo(&self) -> bool {
        self.demo.is_some()
    }
    pub fn checking(&self) -> bool {
        matches!(self.pending, Pending::Input(_))
    }
    pub fn finish(&mut self) {
        self.closed = true;
    }
    pub fn presented(&mut self, frame: &Dashboard) {
        self.shown = frame.shield_revision;
    }
    pub fn feed(&mut self, bytes: &[u8], now: u64) {
        for (start, update) in self.reports.feed(bytes, now) {
            let result = update["result"].text();
            if !result.is_empty() {
                if matches!(self.pending, Pending::Client) {
                    self.log.line(
                        now,
                        match result {
                            "Key submitted" => "Shield key submitted via Android TV Remote",
                            "Preview only" => "Shield preview. No key sent.",
                            _ => "Shield key unavailable or screen changed",
                        },
                    );
                }
                self.pending = Pending::Idle;
                self.feedback = result.into();
            } else if self.report.is_object()
                && update.is_object()
                && self.report["revision"] != update["revision"]
            {
                self.last = Key::None;
                if self.checking() {
                    self.feedback = "Screen changed".into();
                    self.pending = Pending::Idle;
                } else {
                    self.feedback.clear();
                }
            }
            self.report = update;
            self.received = start;
        }
    }
    pub fn press(&mut self, key: Key, tool: Tool, now: u64) -> Option<String> {
        if let Some(tv) = &mut self.demo
            && tool != Tool::None
        {
            match tool {
                Tool::Link => tv.online = !tv.online,
                Tool::Standby => tv.awake = !tv.awake,
                Tool::Input => tv.other_input = !tv.other_input,
                Tool::Loss => tv.receiver_online = !tv.receiver_online,
                _ => {}
            }
            self.current = if !tv.receiver_online {
                ""
            } else if tv.other_input {
                "BD"
            } else {
                &self.required
            }
            .to_owned();
            self.last = Key::None;
            return None;
        }
        let (action, label, media) = button(key)?;
        if !matches!(self.pending, Pending::Idle) {
            return None;
        }
        let frame = self.snapshot(now);
        if !self.demo() && (self.shown.is_none() || self.shown != frame.shield_revision) {
            return None;
        }
        let controls = frame.face.controls;
        if !(if media {
            controls.playback
        } else {
            controls.navigation
        }) {
            return None;
        }
        self.last = key;
        self.pressed = now;
        if let Some(tv) = &mut self.demo {
            navigate(tv, key);
            self.log.media(now, Scene::Shield, key, "Android TV model");
            return None;
        }
        self.log.line(
            now,
            format!("Requested Shield {label} via Android TV client"),
        );
        let line = format!("{} {action}\n", self.shown?);
        if !self.required.is_empty() {
            self.pending = Pending::Input(line);
            return None;
        }
        self.pending = Pending::Client;
        Some(line)
    }
    pub fn update_input(&mut self, poll: &Poll, now: u64) -> Option<String> {
        let zone = poll.current(now);
        self.standby = zone.is_some_and(|z| z.power == Power::Standby);
        let input = zone
            .filter(|z| z.power == Power::On)
            .map_or("", |z| &z.input);
        if input != self.current {
            self.feedback.clear();
            self.last = Key::None;
            self.current = input.into();
        }
        if !self.checking() {
            return None;
        }
        if self.current != self.required
            || self.closed
            || now.saturating_sub(self.received) >= 3000
            || now.saturating_sub(self.pressed) >= 1000
        {
            self.pending = Pending::Idle;
            self.feedback = "Tap cancelled".into();
            self.log.line(
                now,
                "Shield tap cancelled during Denon input check. No key sent.",
            );
            return None;
        }
        if poll.zone_started() <= self.pressed {
            return None;
        }
        let Pending::Input(line) = mem::replace(&mut self.pending, Pending::Client) else {
            unreachable!()
        };
        Some(line)
    }
    pub fn snapshot(&self, now: u64) -> Dashboard {
        let demo = self.demo.as_ref();
        let mut d = Dashboard {
            tv_screen: demo.cloned(),
            ..Default::default()
        };
        let f = &mut d.face;
        f.view = View::Keypad;
        f.standalone_keypad = true;
        let report = &self.report;
        let revision = report["revision"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok());
        let fresh = !self.closed && revision.is_some() && now.saturating_sub(self.received) < 3000;
        d.connected = demo.map_or(fresh, |tv| tv.online);
        let live = fresh && report["live"] == true;
        let power = demo.map(|tv| tv.awake).or_else(|| {
            if fresh {
                report["is_on"].as_bool()
            } else {
                None
            }
        });
        let awake = power == Some(true);
        let app = if awake { report["app_id"].text() } else { "" };
        let matches = self.required.is_empty() || self.current == self.required;
        f.controls.navigation = d.connected && awake && matches;
        if !self.demo() && f.controls.navigation {
            d.shield_revision = revision;
        }
        f.controls.playback = f.controls.navigation && demo.map_or(!app.is_empty(), |tv| tv.opened);
        f.source = if self.demo() {
            "SHIELD DEMO"
        } else if !fresh {
            "SHIELD"
        } else if live {
            "SHIELD LIVE"
        } else {
            "SHIELD PREVIEW"
        }
        .into();
        f.warning = !f.controls.navigation;
        if f.controls.navigation && now.saturating_sub(self.pressed) < 280 {
            f.highlight = self.last;
        }
        let label = button(self.last).map_or("", |b| b.1);
        if !self.required.is_empty() {
            let current = if self.standby {
                "Standby"
            } else if self.current.is_empty() {
                "Unknown"
            } else {
                &self.current
            };
            d.extra_rows[0] = row("Denon input", current);
            d.extra_rows[1] = row("Shield input", &self.required);
        }
        if let Some(tv) = demo {
            d.hint = if tv.opened {
                "Try Play / Pause or Next. Back returns to the apps."
            } else {
                "Use the arrows and OK to open a sample app."
            }
            .into();
            d.status = if !tv.opened {
                "Choose an app"
            } else if tv.playing {
                "Playing"
            } else {
                "Paused"
            }
            .into();
            d.note = if label.is_empty() {
                "Simulated device".into()
            } else {
                format!("Last button    {label}")
            };
        } else {
            d.hint = if live {
                "Keys go directly to the paired device. Check the TV for results."
            } else {
                "Preview only. No keys go to the paired device."
            }
            .into();
            let model = if fresh { report["model"].text() } else { "" };
            d.rows = [
                row("Model", shown(model)),
                row(
                    "Power",
                    match power {
                        None => "Unknown",
                        Some(true) => "On",
                        Some(false) => "Standby",
                    },
                ),
                row("Foreground", shown(app)),
                row("Last button", shown(label)),
            ];
            let waiting = matches!(self.pending, Pending::Client);
            d.status = if waiting {
                "Waiting for client"
            } else if self.feedback.is_empty() {
                "Ready"
            } else {
                &self.feedback
            }
            .into();
            d.note = if !waiting
                && matches!(self.feedback.as_str(), "Tap cancelled" | "Screen changed")
            {
                "No key sent"
            } else if live {
                "Check the picture for the result"
            } else {
                "Keys stay on this computer"
            }
            .into();
        }
        if self.checking() {
            d.status = "Checking input".into();
            d.note = "Waiting for a new Denon reading".into();
        }
        if !d.connected {
            d.status = if self.demo() {
                "Offline"
            } else if self.closed {
                "Disconnected"
            } else if report.is_null() {
                "Connecting"
            } else {
                "Feed expired"
            }
            .into();
            d.note = if self.demo() {
                "Reconnect to use the remote"
            } else {
                "No keys available"
            }
            .into();
            d.hint = if self.demo() {
                "The demo drops taps while offline."
            } else {
                "The remote waits for a fresh Android TV report."
            }
            .into();
        } else if !awake {
            d.status = if power.is_some() {
                "Standby"
            } else {
                "Power unknown"
            }
            .into();
            d.note = "Remote disabled".into();
            d.hint = "This remote never requests wake.".into();
        } else if !matches {
            d.status = if self.standby {
                "Denon standby"
            } else if self.current.is_empty() {
                "Input unknown"
            } else {
                "Other input"
            }
            .into();
            d.note = "Shield keys disabled".into();
            d.hint = if !self.demo() {
                "Waiting for the Shield input. Taps are discarded."
            } else if self.current.is_empty() {
                "Restore the AVR link to check its input."
            } else {
                "Select Shield to return to the remote."
            }
            .into();
        }
        d
    }
}
