use super::*;

impl ShieldRemote {
    pub fn snapshot(&self, now: u64) -> Dashboard {
        let access = self.access(now);
        let mut d = Dashboard {
            tv_screen: self.demo.clone(),
            connected: access.connected,
            shield_revision: access.revision(),
            ..Default::default()
        };
        let face = &mut d.face;
        face.view = View::Keypad;
        face.standalone_keypad = true;
        face.controls.navigation = access.navigation();
        face.controls.playback = access.playback();
        face.warning = !access.navigation();
        face.source = match (&self.demo, access.report) {
            (Some(_), _) => "SHIELD DEMO",
            (_, None) => "SHIELD",
            (_, Some(report)) if report.live => "SHIELD LIVE",
            _ => "SHIELD PREVIEW",
        }
        .into();
        if access.navigation() && now.saturating_sub(self.pressed) < 280 {
            face.highlight = self.last;
        }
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

        let label = Button::for_key(self.last).map_or("", |b| b.label);
        if let Some(tv) = &self.demo {
            demo_status(&mut d, tv, label);
        } else {
            self.client_status(&mut d, access.report, label);
        }
        if !access.navigation() {
            self.disabled_status(&mut d, &access);
        } else if self.checking() {
            d.status = "Checking input".into();
            d.note = "Waiting for a new Denon reading".into();
        }
        d
    }

    fn client_status(&self, d: &mut Dashboard, report: Option<&Report>, label: &str) {
        let live = report.is_some_and(|r| r.live);
        let power = report.and_then(|r| r.is_on);
        let model = report.and_then(|r| r.model.as_deref()).unwrap_or_default();
        let app = report.map_or("", Report::app);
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
        d.note =
            if !waiting && matches!(self.feedback.as_str(), "Tap cancelled" | "Screen changed") {
                "No key sent"
            } else if live {
                "Check the picture for the result"
            } else {
                "Keys stay on this computer"
            }
            .into();
        d.hint = if live {
            "Keys go directly to the paired device. Check the TV for results."
        } else {
            "Preview only. No keys go to the paired device."
        }
        .into();
    }

    fn disabled_status(&self, d: &mut Dashboard, access: &Access<'_>) {
        if !access.connected {
            d.status = if self.demo() {
                "Offline"
            } else if self.closed {
                "Disconnected"
            } else if self.report.is_none() {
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
        } else if access.power != Some(true) {
            d.status = if access.power.is_some() {
                "Standby"
            } else {
                "Power unknown"
            }
            .into();
            d.note = "Remote disabled".into();
            d.hint = "This remote never requests wake.".into();
        } else {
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
    }
}

fn demo_status(d: &mut Dashboard, tv: &DemoTv, label: &str) {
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
}
