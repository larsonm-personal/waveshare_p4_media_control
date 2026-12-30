//! Webmin authorization, input and routing on the room owner.
//! A request may change control ownership even when the picture is unchanged.
use super::*;
use puck_policy::dial::browser::{Reject, submit};

impl Room {
    fn input(&mut self, browser: &Browser, form: &Json) -> Answer {
        let input = submit(form.text().as_bytes()).map_err(|reason| match reason {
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
            && !browser.setup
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
            Some((&browser.id, input.version)),
        )?;
        let header = self.public_frame();
        let mut result = json!({
            "message":self.message,
            "pairing":browser.setup,
            "inputVersion":header["version"]
        });
        result["dial"] = header;
        if !self.open_form.is_empty() {
            result.set("setupDevice", self.open_form.as_str());
        }
        Ok(result)
    }
    pub(super) fn authorize_browser(
        &mut self,
        id: String,
        action: &str,
        form: &Json,
        post: bool,
    ) -> Answer<Browser> {
        let t = now();
        if self.window.deadline != 0 && t >= self.window.deadline {
            self.end_setup();
        }
        if self.capture.active() && t >= self.capture.deadline() {
            self.capture.tick(t);
        }
        if post && action == "logout" {
            if id == self.control_browser {
                self.control_browser.clear();
                controls::takeover();
            }
            if id == self.setup_owner {
                self.end_setup();
            }
            if let Some(a) = self.attempt.as_ref().filter(|a| a.owner == id) {
                if a.pending() {
                    let name = a.device.clone();
                    self.bind(&name);
                }
                self.cancel_attempt();
            }
            if self.capture.owns(&id) {
                self.capture.discard();
            }
            return Ok(Browser {
                id,
                ..Browser::default()
            });
        }
        if self.in_setup() {
            return Err(Problem::conflict("Finish setup on the puck."));
        }
        if post && action == "allow-pairing" {
            let allow = form["allow"]
                .as_bool()
                .ok_or("Expected a pairing choice.")?;
            if allow || id == self.setup_owner {
                self.end_setup();
            }
            if allow {
                self.window = self
                    .review
                    .open(t)
                    .ok_or_else(|| Problem::conflict("Could not open setup."))?;
                self.setup_owner.clone_from(&id);
                self.cursor.authorized();
            }
        }
        Ok(Browser {
            setup: self.window.id != 0 && id == self.setup_owner,
            id,
            on_dial: false,
        })
    }
    pub(super) fn api(
        &mut self,
        browser: &Browser,
        action: &str,
        form: Json,
        post: bool,
    ) -> Answer {
        match (action, post) {
            ("logout", true) => return Ok(Json::object()),
            ("dial", true) => return Err("Read the dial with GET.".into()),
            ("state", false) | ("allow-pairing", true) => {}
            ("buttons", false) => return self.button_form(),
            (_, false) => return Err(Problem::new("Unknown Webmin page.", 404)),
            ("input", true) => return self.input(browser, &form),
            ("remote-view", true) => return Ok(self.settings.drawings(&self.dial)?),
            ("remote-position", true) => {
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
            ("denon-recording", true) => return self.recording(browser, &form),
            ("cast", true) => {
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
            ("refresh", true) => {
                for device in self.devices.values() {
                    device.worker.refresh();
                }
            }
            ("watch", true) => {
                let active = form["active"].as_bool().ok_or("Expected a watch status.")?;
                if self.watch != active {
                    self.watch = active;
                    self.cancel_attempt();
                    self.enrollment = None;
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
            ("operation", true) => return self.poll(browser, &form),
            _ => return self.settings_api(browser, action, form),
        }
        Ok(self.dashboard(browser))
    }
}
