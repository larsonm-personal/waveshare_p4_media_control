//! Webmin authorization, input and routing on the room owner.
//! A request may change control ownership even when the picture is unchanged.
use super::*;
use puck_controller::view::Reply;
use puck_policy::dial::browser::{Reject, Submission};
use puck_webmin::{Command, Operation};

pub(super) enum Access {
    Current,
    Infrared,
    Observe,
    Status,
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
        let previous = self.frame.feedback.as_ref().map(|n| n.id);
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
        if let Some(n) = &self.frame.feedback
            && Some(n.id) != previous
        {
            result.set("receipt", n.id);
        }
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
        self.routes.expire(t);
        if matches!(access, Access::Logout) {
            if self.text_receipt.as_ref().is_some_and(|r| r.browser == id) {
                self.text_receipt = None;
            }
            if self.routes.owns(id) {
                self.routes.clear();
            }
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
        #[cfg(feature = "emulator")]
        let ir_access =
            self.infrared.active() && matches!(access, Access::Infrared | Access::Pairing(true));
        #[cfg(not(feature = "emulator"))]
        let ir_access = false;
        if self.in_setup()
            || self.card.visible()
                && !ir_access
                && !matches!(
                    access,
                    Access::Observe | Access::Status | Access::Pairing(false)
                )
        {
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
            Command::Post(Operation::Setup(puck_webmin::Setup::IrLearning), _) => Access::Infrared,
            Command::Logout => Access::Logout,
            Command::State
            | Command::Dial(_)
            | Command::History
            | Command::Recovery
            | Command::ScenePreview(_) => Access::Observe,
            Command::Pairing(allow) => Access::Pairing(allow),
            _ => Access::Current,
        };
        let browser = self.authorize_browser(id, access)?;
        let data = match command {
            Command::Recovery => return Ok(Reply::deferred(self.recovery.snapshot(now()))),
            Command::History => return Ok(self.history_reply()),
            Command::ScenePreview(slot) => {
                let mut plan = self
                    .dial
                    .scene
                    .preview(slot, now())
                    .ok_or_else(|| Problem::new("Choose an installed scene.", 404))?;
                plan.set("revision", self.draft_version());
                plan["version"] = self.public_frame()["version"].clone();
                plan
            }
            Command::Dial(seen) => return self.dial_reply(&browser, seen),
            Command::State | Command::Pairing(_) => self.dashboard(&browser),
            Command::Logout => Json::object(),
            Command::ButtonForm => self.button_form()?,
            Command::Input(input) => self.input(&browser, input)?,
            Command::ShieldText {
                version,
                revision,
                text,
            } => self.type_text(browser.id, version, revision, text)?,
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
            Operation::RouteRecording => return self.route_recording(browser.id, &form),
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
                    self.recovery.watch(now(), active);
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
