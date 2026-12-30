//! Each button is allowed only against the report presented on screen.
//! A remote linked to an AVR also waits for a fresh receiver poll.
use super::*;
use puck_dial::model::{Scene, View};
use puck_room::Log;
use serde::Deserialize;

mod display;
#[cfg(test)]
mod tests;

const REPORT_LIFETIME_MS: u64 = 3_000;
const INPUT_WAIT_MS: u64 = 1_000;

#[derive(Deserialize)]
struct Report {
    revision: u32,
    is_on: Option<bool>,
    model: Option<String>,
    app_id: Option<String>,
    #[serde(default)]
    live: bool,
    #[serde(default)]
    result: String,
}

impl Report {
    fn same_screen(&self, other: &Self) -> bool {
        self.revision == other.revision
            && self.is_on == other.is_on
            && self.app_id == other.app_id
            && self.live == other.live
    }

    fn app(&self) -> &str {
        if self.is_on == Some(true) {
            self.app_id.as_deref().unwrap_or_default()
        } else {
            ""
        }
    }
}

#[derive(Clone, Copy)]
struct Button {
    action: &'static str,
    label: &'static str,
    media: bool,
}

impl Button {
    fn for_key(key: Key) -> Option<Self> {
        use Key::*;
        let (command, label) = match key {
            NavUp => (key, "Up"),
            NavDown => (key, "Down"),
            NavLeft => (key, "Left"),
            NavRight => (key, "Right"),
            Select => (key, "OK"),
            Back => (NavBack, "Back"),
            Home => (NavHome, "Home"),
            Play => (key, "Play / Pause"),
            Previous => (key, "Previous"),
            Next => (key, "Next"),
            _ => return Option::None,
        };
        Some(Self {
            action: command.command()?,
            label,
            media: matches!(key, Play | Previous | Next),
        })
    }
}

#[derive(Clone, Copy)]
struct Request {
    revision: u32,
    button: Button,
}

impl Request {
    fn line(self) -> String {
        format!("{} {}\n", self.revision, self.button.action)
    }
}

#[derive(Default, Clone, Copy)]
enum Pending {
    #[default]
    Idle,
    Input(Request),
    Client,
}

// Keep the input check allocation-free. The renderer reads the same
// permissions, but a key press never needs to build a Dashboard.
struct Access<'a> {
    report: Option<&'a Report>,
    connected: bool,
    power: Option<bool>,
    matches_input: bool,
    has_player: bool,
}

impl Access<'_> {
    fn navigation(&self) -> bool {
        self.connected && self.power == Some(true) && self.matches_input
    }

    fn playback(&self) -> bool {
        self.navigation() && self.has_player
    }

    fn allows(&self, button: Button) -> bool {
        if button.media {
            self.playback()
        } else {
            self.navigation()
        }
    }

    fn revision(&self) -> Option<u32> {
        if self.navigation() {
            Some(self.report?.revision)
        } else {
            None
        }
    }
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
    report: Option<Report>,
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
    fn access(&self, now: u64) -> Access<'_> {
        let matches_input = self.required.is_empty() || self.current == self.required;
        if let Some(tv) = &self.demo {
            return Access {
                report: None,
                connected: tv.online,
                power: Some(tv.awake),
                matches_input,
                has_player: tv.opened,
            };
        }
        let report = self
            .report
            .as_ref()
            .filter(|_| !self.closed && now.saturating_sub(self.received) < REPORT_LIFETIME_MS);
        Access {
            report,
            connected: report.is_some(),
            power: report.and_then(|r| r.is_on),
            matches_input,
            has_player: report.is_some_and(|r| !r.app().is_empty()),
        }
    }

    pub fn feed(&mut self, bytes: &[u8], now: u64) {
        for (start, mut update) in self.reports.feed::<Report>(bytes, now) {
            let same = match (&self.report, &update) {
                (Some(previous), Some(next)) => previous.same_screen(next),
                _ => false,
            };
            if !same {
                self.shown = None;
                self.last = Key::None;
                self.feedback.clear();
                if matches!(self.pending, Pending::Input(_)) {
                    self.feedback = "Screen changed".into();
                    self.pending = Pending::Idle;
                }
            }
            if let Some(report) = &mut update
                && !report.result.is_empty()
            {
                if matches!(self.pending, Pending::Client) {
                    self.log.line(
                        now,
                        match report.result.as_str() {
                            "Key submitted" => "Shield key submitted via Android TV Remote",
                            "Preview only" => "Shield preview. No key sent.",
                            _ => "Shield key unavailable or screen changed",
                        },
                    );
                }
                self.pending = Pending::Idle;
                self.feedback = std::mem::take(&mut report.result);
            }
            self.report = update;
            self.received = start;
        }
    }

    pub fn press(&mut self, tap: Tap, now: u64) -> Option<String> {
        if let Tap::Tool(tool) = tap {
            let tv = self.demo.as_mut()?;
            match tool {
                Tool::Link => tv.online = !tv.online,
                Tool::Standby => tv.awake = !tv.awake,
                Tool::Input => tv.other_input = !tv.other_input,
                Tool::Loss => tv.receiver_online = !tv.receiver_online,
                _ => return None,
            }
            let input = if !tv.receiver_online {
                ""
            } else if tv.other_input {
                "BD"
            } else {
                &self.required
            };
            input.clone_into(&mut self.current);
            self.last = Key::None;
            return None;
        }

        let Tap::Key(key) = tap else { return None };
        let button = Button::for_key(key)?;
        let access = self.access(now);
        if !matches!(self.pending, Pending::Idle) || !access.allows(button) {
            return None;
        }
        let revision = access.revision();
        if !self.demo() && (revision.is_none() || revision != self.shown) {
            return None;
        }
        self.last = key;
        self.pressed = now;
        if let Some(tv) = &mut self.demo {
            navigate(tv, key);
            self.log.media(now, Scene::Shield, key, "Android TV model");
            return None;
        }

        let request = Request {
            revision: revision?,
            button,
        };
        self.log.line(
            now,
            format!("Requested Shield {} via Android TV client", button.label),
        );
        if !self.required.is_empty() {
            self.pending = Pending::Input(request);
            return None;
        }
        self.pending = Pending::Client;
        Some(request.line())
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
            input.clone_into(&mut self.current);
        }
        let Pending::Input(request) = self.pending else {
            return None;
        };
        let access = self.access(now);
        if access.revision() != Some(request.revision)
            || self.shown != Some(request.revision)
            || !access.allows(request.button)
            || now.saturating_sub(self.pressed) >= INPUT_WAIT_MS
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
        self.pending = Pending::Client;
        Some(request.line())
    }
}
