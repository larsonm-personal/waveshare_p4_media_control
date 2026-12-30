//! Human-readable status and the desktop preview. Recovery and request
//! handling do not depend on the words displayed here.
use super::*;

impl Activity {
    fn describe(self, change: &str) -> (&'static str, &str) {
        match self {
            Self::Ready => ("Ready", "Turn the dial or tap mute"),
            Self::Reading => ("Reading state", "Pending turns cleared"),
            Self::Remote => ("Remote override", "Pending turns cleared"),
            Self::Wake { lost } => (
                if lost { "Read lost" } else { "Checking level" },
                "No volume request sent yet",
            ),
            Self::Cancelled => ("No change", "Opposite turns cancelled"),
            Self::Collecting => ("Collecting turns", "One request per batch"),
            Self::Limit => ("Limit reached", "Excess steps discarded"),
            Self::Invalid => ("Invalid request", "Pending turns cleared"),
            Self::Sent { lost } => (
                if lost {
                    "Reply lost"
                } else {
                    "Awaiting receiver"
                },
                change,
            ),
            Self::TurnExpired => ("Turn expired", "No volume request sent"),
            Self::TimedOut => ("Timed out", "Refreshing without retry"),
            Self::LevelChecked => ("Level checked", "No volume change"),
            Self::Confirmed => ("Confirmed", change),
            Self::Reconnected => ("Reconnected", "Pending turns cleared"),
            Self::Recovered => ("Recovered", "Reply lost, refreshed without retry"),
        }
    }
}

impl Model {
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
        let (status, note) = self.activity.describe(&self.last_change);
        d.status = if self.dark() {
            "Screen off"
        } else if !self.online {
            "Disconnected"
        } else if !self.indicators.powered {
            "Standby"
        } else {
            status
        }
        .into();
        d.note = if self.indicators.drop_next {
            "Next response will be lost"
        } else if self.dark() {
            "Turn to adjust or tap to wake"
        } else {
            note
        }
        .into();
        d
    }
}
