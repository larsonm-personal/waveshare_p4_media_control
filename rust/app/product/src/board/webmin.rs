//! Webmin authorization, input and routing on the room owner.
//! A request may change control ownership even when the picture is unchanged.
use super::*;
use puck_controller::view::Reply;
use puck_policy::dial::browser::{Reject, Submission};
use puck_webmin::{Command, Operation};

pub(super) enum Access {
    Current,
    Logout,
    Pairing(bool),
}

impl Room {
    fn input(
        &mut self,
        browser: &Browser,
        input: std::result::Result<Submission, Reject>,
    ) -> Answer {
        let input = input.map_err(|reason| match reason {
            Reject::Stale => Problem::conflict("The room changed. Tap again."),
            Reject::Reopen => Problem::conflict("Reopen the remote."),
            Reject::Outside => "Tap outside the dial.".into(),
            Reject::Invalid => "Invalid input.".into(),
        })?;
        if let Action::Handset { revision, .. } = input.action
            && revision.to_string() != self.settings.revision()
        {
            return Err(Problem::conflict("Reopen the remote."));
        }
        if self.frame.page == "pairing"
            && browser.window.is_none()
            && !matches!(input.action, Action::Page(_))
        {
            return Err(Problem::new("Unlock setup first.", 403));
        }
        self.advance(
            Update {
                input: Some(input.action),
                ..Update::default()
            },
            0,
            Some((browser.id, input.version)),
        )?;
        let header = self.public_frame();
        let mut result = json!({
            "message":self.message,
            "pairing":browser.window.is_some(),
            "inputVersion":header["version"]
        });
        result["dial"] = header;
        if !self.pairings.open_form.is_empty() {
            result.set("setupDevice", self.pairings.open_form.as_str());
        }
        Ok(result)
    }
    pub(super) fn authorize_browser(&mut self, id: BrowserId, access: Access) -> Answer<Browser> {
        let t = now();
        if self
            .pairings
            .review
            .window()
            .is_some_and(|w| t >= w.deadline)
        {
            self.end_setup();
        }
        if self.capture.active() && t >= self.capture.deadline() {
            self.capture.tick(t);
        }
        if matches!(access, Access::Logout) {
            if Some(id) == self.control_browser {
                self.control_browser = None;
                controls::takeover();
            }
            if self.pairings.review.window_for(id).is_some() {
                self.end_setup();
            }
            if let Some(a) = self.pairings.attempt.as_ref().filter(|a| a.source.owns(id)) {
                if a.pending() {
                    self.bind(a.device);
                }
                self.cancel_attempt();
            }
            if self.capture.owns(id) {
                self.capture.discard();
            }
            return Ok(Browser { id, window: None });
        }
        if self.in_setup() {
            return Err(Problem::conflict("Finish setup on the puck."));
        }
        if let Access::Pairing(allow) = access {
            if allow || self.pairings.review.window_for(id).is_some() {
                self.end_setup();
            }
            if allow {
                self.pairings
                    .review
                    .open(t, id)
                    .ok_or_else(|| Problem::conflict("Could not open setup."))?;
                self.cursor.authorized();
            }
        }
        Ok(Browser {
            id,
            window: self.pairings.review.window_for(id),
        })
    }
    pub(super) fn web_reply(&mut self, id: BrowserId, command: Command) -> Answer<Reply> {
        let access = match command {
            Command::Logout => Access::Logout,
            Command::Pairing(allow) => Access::Pairing(allow),
            _ => Access::Current,
        };
        let browser = self.authorize_browser(id, access)?;
        let data = match command {
            Command::History => return Ok(self.history_reply()),
            Command::Dial(seen) => return self.dial_reply(&browser, seen),
            Command::State | Command::Pairing(_) => self.dashboard(&browser),
            Command::Logout => Json::object(),
            Command::ButtonForm => self.button_form()?,
            Command::Input(input) => self.input(&browser, input)?,
            Command::MissingPage => return Err(Problem::new("Unknown Webmin page.", 404)),
            Command::Post(action, form) => self.post(&browser, action, form)?,
        };
        self.reply(data)
    }

    fn post(&mut self, browser: &Browser, action: Operation, form: Json) -> Answer {
        match action {
            Operation::Dial => return Err("Read the dial with GET.".into()),
            Operation::RemoteView => return Ok(self.settings.drawings(&self.dial)?),
            Operation::RemotePosition => {
                if form["revision"] != self.settings.revision() {
                    return Err(Problem::conflict("Reopen the remote."));
                }
                let role = form["role"].text();
                self.settings.positions.remember(role, &form["view"])?;
                self.cursor.publish();
                {
                    let _save = timing::Span::new("positionSave");
                    self.settings.flush();
                    self.cursor.flushed();
                }
                if self.frame.role == role {
                    self.advance(
                        Update {
                            position: true,
                            ..Update::default()
                        },
                        0,
                        None,
                    )?;
                }
            }
            Operation::DenonRecording => return self.recording(browser, &form),
            Operation::Cast => {
                match form["action"].text() {
                    "start" => self.watch_cast(true)?,
                    "stop" => self.watch_cast(false)?,
                    _ => return Err("Choose Start or Stop for Cast.".into()),
                }
                self.cast_message.clear();
                self.advance(
                    Update {
                        refresh: true,
                        ..Update::default()
                    },
                    0,
                    None,
                )?;
            }
            Operation::Refresh => {
                for device in self.devices.values() {
                    device.worker.refresh();
                }
            }
            Operation::Watch => {
                let active = form["active"].as_bool().ok_or("Expected a watch status.")?;
                if self.watch != active {
                    self.watch = active;
                    self.cancel_attempt();
                    self.pairings.enrollment = None;
                    self.cursor.disconnected();
                    self.bind_all();
                    self.observe(now());
                    self.advance(
                        Update {
                            refresh: true,
                            ..Update::default()
                        },
                        0,
                        None,
                    )?;
                }
            }
            Operation::Poll => return self.poll(browser, &form),
            Operation::Inspect(query) => return self.inspect_equipment(browser, query, &form),
            Operation::Setup(edit) => return self.settings_api(browser, edit, form),
        }
        Ok(self.dashboard(browser))
    }
}
