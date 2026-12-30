//! Parse Webmin equipment requests. All changes pass the setup gate
//! before they reach an individual device or the handset editor.
use super::*;
use assistant_client::remote;
use equipment::ShieldAttempt;
use puck_profiles::take_field;
use puck_webmin::{Account, Inspect, Setup};

fn audio(d: &Json, session: &str) -> Json {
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
        fields[key] = if s[key].is_null() {
            json!({ "issue": "Not reported" })
        } else {
            json!({ "value": s[key] })
        };
    }
    fields["sound"] = json!({ "value": d["sound"].text() });
    json!({"checked":reports::seconds(),"session":session,"model":d["model"],"input":d["input"],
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
                Ok(audio(&receiver, self.settings.revision()))
            }
        }
    }

    pub(in crate::board) fn settings_api(
        &mut self,
        browser: &Browser,
        action: Setup,
        form: Json,
    ) -> Answer {
        if browser.window.is_none() {
            return Err(Problem::new(
                "Confirm the Webmin password to change equipment.",
                403,
            ));
        }
        let device = form["device"].text();
        match action {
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
            Setup::CancelPairing => self.cancel_pairing(browser, device),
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
        if !self.settings.edit_remotes(form)? {
            return Err(Problem::conflict(
                "Reopen Remote layouts to see the latest changes.",
            ));
        }
        self.configure()?;
        Ok(self.dashboard(browser))
    }
    fn cancel_pairing(&mut self, browser: &Browser, device: &str) -> Answer {
        let Some(device) = Endpoint::named(device) else {
            return Ok(Json::object());
        };
        if device == Endpoint::Assistant {
            self.pairings.enrollment = None;
        }
        if let Some(a) = self
            .pairings
            .attempt
            .as_ref()
            .filter(|a| a.source.owns(browser.id) && a.device == device)
        {
            if a.pending() {
                self.bind(device);
            }
            self.cancel_attempt();
        }
        if device == Endpoint::Shield && self.pairings.shield_prompt {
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
        let request = Box::new(ShieldAttempt {
            configuration: self.settings.generation,
            owner: browser.id,
            host: host.into(),
            attempt: attempt.into(),
        });
        let op = if start {
            Op::StartShield(request)
        } else {
            Op::PairShield { request, code }
        };
        self.begin(Requester::Web(browser.id), Endpoint::Shield, Job::new(op))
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
