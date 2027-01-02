//! Parse Webmin equipment requests. All changes pass the setup gate
//! before they reach an individual device or the handset editor.
use super::*;
use assistant_client::remote;
use equipment::ShieldAttempt;
use puck_profiles::take_field;
use puck_webmin::{Account, Inspect, Setup};

fn audio(d: &Json, session: &str, signal_at: u64) -> Json {
    // An omitted mode or HDMI description arrives as an empty string.
    // It cannot establish a change or a restore. False is a real setting.
    let setting = |value: &Json| {
        if value.is_null() || value == "" {
            json!({ "issue": "Not reported" })
        } else {
            json!({ "value": value })
        }
    };
    let s = &d["signal"];
    let mut fields = Json::object();
    for key in [
        "channels",
        "hdmi_in",
        "hdr_in",
        "hdmi_out",
        "hdr_out",
        "compression",
        "loudness",
        "dynamic_eq",
        "dynamic_volume",
    ] {
        fields[key] = setting(&s[key]);
    }
    fields["sound"] = setting(&d["sound"]);
    let checked = reports::observed_at(now().saturating_sub(signal_at));
    json!({"checked":checked,"signal_ms":signal_at,"session":session,"model":d["model"],"input":d["input"],
        "codec":s["codec"].text(),"rate":s["rate"].text(),"compression_limit":d["compression_limit"].text(),"settings":fields})
}

impl Room {
    pub(in crate::board) fn inspect_equipment(
        &mut self,
        browser: &Browser,
        action: Inspect,
        form: &Json,
    ) -> Answer {
        match action {
            Inspect::SceneInputs => self.begin(
                Requester::Web(browser.id),
                Endpoint::Denon,
                Job::new(Op::Inputs),
            ),
            Inspect::Picture => self.begin(
                Requester::Web(browser.id),
                Endpoint::Tv,
                Job::new(Op::Picture(form["group"].string())),
            ),
            Inspect::DenonAudio => {
                let receiver = self
                    .reports
                    .receiver_report()
                    .filter(|r| r.contains("signal"))
                    .ok_or("No active receiver signal.")?;
                // A zone-only refresh can carry older diagnostics. Only a new
                // signal poll may advance the change or restore comparison.
                let signal_at = self
                    .devices
                    .get(Endpoint::Denon)
                    .filter(|link| self.watch && link.linked())
                    .map(|link| link.sample.signal_at)
                    .filter(|at| *at != 0)
                    .ok_or("No active receiver signal.")?;
                if form["after_ms"]
                    .as_u64()
                    .is_some_and(|after| signal_at <= after)
                {
                    return Err(Problem::conflict(
                        "Waiting for fresh Denon audio settings. Try this reading again in a few seconds.",
                    ));
                }
                Ok(audio(&receiver, self.settings.revision(), signal_at))
            }
        }
    }

    pub(in crate::board) fn settings_api(
        &mut self,
        browser: &Browser,
        action: Setup,
        form: Json,
    ) -> Answer {
        let Some(window) = browser.window else {
            return Err(Problem::new(
                "Confirm the Webmin password to change equipment.",
                403,
            ));
        };
        if matches!(action, Setup::Forget | Setup::Assistant(Account::Forget))
            && form["revision"] != self.setup_revision(window.id)
        {
            return Err(Problem::conflict(
                "Setup changed. Check the saved connection again.",
            ));
        }
        let device = form["device"].text();
        match action {
            #[cfg(feature = "emulator")]
            Setup::IrLearning => self.ir_learning(window.deadline, &form),
            #[cfg(not(feature = "emulator"))]
            Setup::IrLearning => Err(Problem::new("IR practice needs the virtual room.", 404)),
            Setup::IrDestinations | Setup::IrCommands => {
                let entity = if action == Setup::IrCommands {
                    let id = form["entity_id"].text();
                    if !id.starts_with("infrared.") || !remote(id) {
                        return Err("Select a Home Assistant infrared emitter.".into());
                    }
                    Some(id.to_owned())
                } else {
                    None
                };
                self.begin(
                    Requester::Web(browser.id),
                    Endpoint::Assistant,
                    Job::new(Op::Catalog(entity)),
                )
            }
            Setup::RemoteSettings => self.remote_settings(browser, &form),
            Setup::Discover => {
                let target = if device == "all" {
                    None
                } else {
                    Some(
                        Endpoint::named(device)
                            .filter(|id| Endpoint::PAIRABLE.contains(id))
                            .ok_or("Unknown device type.")?,
                    )
                };
                self.begin(
                    Requester::Web(browser.id),
                    Endpoint::Discovery,
                    Job::new(Op::Discover(target)),
                )
            }
            Setup::Assistant(account) => self.assistant_setup(browser, account, form),
            Setup::Forget if device == "home_assistant" => {
                self.assistant_setup(browser, Account::Forget, form)
            }
            Setup::CancelPairing => self.cancel_pairing(browser, device, form["attempt"].text()),
            Setup::Denon | Setup::Tv => {
                let device = if action == Setup::Denon {
                    Endpoint::Denon
                } else {
                    Endpoint::Tv
                };
                self.pair_device(
                    Requester::Web(browser.id),
                    device,
                    form["host"].text(),
                    form["model"].text(),
                    form["replace"].text(),
                    form["attempt"].text(),
                )
            }
            Setup::ShieldStart | Setup::Shield => {
                self.pair_shield(browser, form, action == Setup::ShieldStart)
            }
            Setup::Forget => self.forget_device(browser, device),
            Setup::Unknown => Err(Problem::new("This control is unavailable.", 404)),
        }
    }
    fn remote_settings(&mut self, browser: &Browser, form: &Json) -> Answer {
        if form.fields().next().is_none() {
            let mut menu = self.settings.remote_menu()?;
            #[cfg(feature = "emulator")]
            {
                menu["recorder"] = self.recorder_menu();
            }
            menu["tv_inputs"] = self
                .devices
                .get(Endpoint::Tv)
                .and_then(|d| d.sample.tv())
                .map_or_else(Json::object, |tv| json!(&*tv.inputs));
            return Ok(menu);
        }
        let (_, light) = self.dial.direct.control.operations();
        if self.cursor.run() != 0
            || self.dial.direct.control.deadline().is_some()
            || self.dial.direct.busy()
            || light != 0
        {
            return Err(Problem::conflict("Wait for the current action to finish."));
        }
        #[cfg(feature = "emulator")]
        self.check_recorder(form)?;
        if !self.settings.edit_remotes(form)? {
            return Err(Problem::conflict(
                "Reopen Remote layouts to see the latest changes.",
            ));
        }
        self.configure()?;
        Ok(self.dashboard(browser))
    }
    fn cancel_pairing(&mut self, browser: &Browser, device: &str, attempt: &str) -> Answer {
        let Some(device) = Endpoint::named(device) else {
            return Ok(Json::object());
        };
        // An old form can be cancelled after a new prompt has opened in the
        // same browser. Never cancel a dial operation or an unrelated job.
        if attempt.is_empty() {
            return Ok(Json::object());
        }
        if device == Endpoint::Assistant {
            self.pairings
                .enrollment
                .take_if(|s| s.matches(browser.id, attempt));
        }
        // The Shield prompt outlives its start job, until a code is consumed.
        let mut reset = false;
        if device == Endpoint::Shield
            && let Some(prompt) = self.pairings.shield_prompt.upgrade()
        {
            if prompt.owner != browser.id || prompt.attempt != attempt {
                return Ok(Json::object());
            }
            reset = true;
        }
        if let Some(a) = self.pairings.attempt.as_ref().filter(|a| {
            a.source == Requester::Web(browser.id) && a.device == device && a.form_id == attempt
        }) {
            reset |= a.pending();
            self.cancel_attempt();
        }
        if reset {
            self.bind(device);
        }
        Ok(Json::object())
    }
    fn check_address(&self, device: Endpoint, host: &str, replace: &str) -> Answer<()> {
        if !local(host) {
            return Err("Enter the device IPv4 address on the current Wi-Fi.".into());
        }
        let old = self.settings.saved.address(device);
        if !old.is_empty() && old != host && replace != old {
            return Err(Problem::conflict(
                "Confirm the saved address before replacing it.",
            ));
        }
        Ok(())
    }

    pub(super) fn pair_device(
        &mut self,
        source: Requester,
        device: Endpoint,
        host: &str,
        model: &str,
        replace: &str,
        attempt: &str,
    ) -> Answer {
        self.check_address(device, host, replace)?;
        let op = match device {
            Endpoint::Denon => {
                if !(1..=80).contains(&model.len()) {
                    return Err("Enter the receiver model.".into());
                }
                Op::PairDenon {
                    host: host.into(),
                    model: model.into(),
                }
            }
            Endpoint::Tv => Op::PairTv(host.into()),
            _ => return Err("Review change in Webmin.".into()),
        };
        if device == Endpoint::Tv && matches!(source, Requester::Web(_)) {
            if !(1..=64).contains(&attempt.len()) {
                return Err("Start pairing again.".into());
            }
            return self.begin_form(source, device, Job::new(op), attempt);
        }
        self.begin(source, device, Job::new(op))
    }

    fn pair_shield(&mut self, browser: &Browser, mut form: Json, start: bool) -> Answer {
        let code = take_field(&mut form, "code").unwrap_or_default();
        let host = form["host"].text();
        self.check_address(Endpoint::Shield, host, form["replace"].text())?;
        let attempt = form["attempt"].text();
        if !(1..=64).contains(&attempt.len()) {
            return Err("Request a new code.".into());
        }
        let request = ShieldAttempt {
            configuration: self.settings.generation,
            owner: browser.id,
            host: host.into(),
            attempt: attempt.into(),
        };
        let source = Requester::Web(browser.id);
        if start {
            let request = Arc::new(request);
            let prompt = Arc::downgrade(&request);
            let result = self.begin_form(
                source,
                Endpoint::Shield,
                Job::new(Op::StartShield(request)),
                attempt,
            )?;
            self.pairings.shield_prompt = prompt;
            Ok(result)
        } else {
            let op = Op::PairShield {
                request: Box::new(request),
                code,
            };
            self.begin_form(source, Endpoint::Shield, Job::new(op), attempt)
        }
    }
    fn forget_device(&mut self, browser: &Browser, device: &str) -> Answer {
        let device = Endpoint::named(device)
            .filter(|id| matches!(id, Endpoint::Denon | Endpoint::Tv | Endpoint::Shield))
            .filter(|id| self.devices.get(*id).is_some())
            .ok_or("Unknown equipment.")?;
        if device == Endpoint::Denon {
            self.clear_ceiling()?;
        }
        self.settings
            .saved
            .forget(&Nvs, device)
            .map_err(|_| "Could not clear this connection.")?;
        self.bind(device);
        Media::sync();
        self.settings.changed();
        self.observe(now());
        self.advance(
            Update {
                refresh: true,
                ..Update::default()
            },
            0,
            None,
        )?;
        Ok(self.dashboard(browser))
    }
}
