//! Parse Webmin equipment requests. All changes pass the setup gate
//! before they reach an individual device or the handset editor.
use super::*;
use media_clients::assistant::remote;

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
            obj!("issue"=>"Not reported")
        } else {
            obj!("value"=>s[key])
        };
    }
    fields["sound"] = obj!("value"=>d["sound"].text());
    json!({"checked":reports::seconds(),"session":session,"model":d["model"],"input":d["input"],
        "codec":s["codec"].text(),"rate":s["rate"].text(),"compression_limit":d["compression_limit"].text(),"settings":fields})
}

impl Room {
    pub(in crate::board) fn settings_api(
        &mut self,
        browser: &Browser,
        action: &str,
        form: Json,
    ) -> Answer {
        match action {
            "scene-inputs" => {
                return self.begin(browser, "denon", Job::new(Op::Inputs, Json::Null));
            }
            "picture" => {
                return self.begin(
                    browser,
                    "tv",
                    Job::new(Op::Picture, obj!("group"=>form["group"])),
                );
            }
            "denon-audio" => {
                let receiver = &self.readings["denon"];
                if !receiver.contains("signal") {
                    return Err("No active receiver signal.".into());
                }
                return Ok(audio(receiver, self.settings.revision()));
            }
            _ => {}
        }
        if !browser.setup {
            return Err(Problem::new(
                "Confirm the Webmin password to change equipment.",
                403,
            ));
        }
        let device = form["device"].text();
        match action {
            "ir-destinations" | "ir-commands" => {
                let mut data = Json::object();
                if action == "ir-commands" {
                    let id = form["entity_id"].text();
                    if !id.starts_with("infrared.") || !remote(id) {
                        return Err("Select a Home Assistant infrared emitter.".into());
                    }
                    data.set("entity_id", id);
                }
                self.begin(browser, "home_assistant", Job::new(Op::Catalog, data))
            }
            "remote-settings" => self.remote_settings(browser, &form),
            "discover" => {
                let kind = form["device"].text();
                if !matches!(kind, "all" | "denon" | "tv" | "shield" | "home_assistant") {
                    return Err("Unknown device type.".into());
                }
                self.begin(
                    browser,
                    "discovery",
                    Job::new(Op::Discover, obj!("device"=>kind)),
                )
            }
            "switches" | "check-links" | "assign" => self.assistant_setup(browser, action, form),
            "forget" if device == "home_assistant" => self.assistant_setup(browser, action, form),
            "cancel-pairing" => self.cancel_pairing(browser, device),
            "denon" | "tv" | "shield-start" | "shield" => self.pair_device(browser, action, &form),
            "forget" => self.forget_device(browser, device),
            _ => Err(Problem::new("This control is unavailable.", 404)),
        }
    }
    fn remote_settings(&mut self, browser: &Browser, form: &Json) -> Answer {
        if form.fields().next().is_none() {
            let mut menu = self.settings.remote_menu()?;
            menu["tv_inputs"] = self
                .devices
                .get("tv")
                .filter(|d| d.sample.inputs.is_object())
                .map_or_else(Json::object, |d| d.sample.inputs.clone());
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
        if device == "home_assistant" {
            self.enrollment = None;
        }
        if let Some(a) = self
            .attempt
            .as_ref()
            .filter(|a| a.owner == browser.id && a.device == device)
        {
            if a.pending() {
                self.bind(device);
            }
            self.cancel_attempt();
        }
        if device == "shield" && self.shield_prompt {
            self.bind("shield");
        }
        Ok(Json::object())
    }
    fn pair_device(&mut self, browser: &Browser, action: &str, form: &Json) -> Answer {
        let name = if action == "shield-start" {
            "shield"
        } else {
            action
        };
        let host = form["host"].text();
        if !local(host) {
            return Err("Enter the device IPv4 address on the current Wi-Fi.".into());
        }
        let old = self.settings.saved.get(name);
        if !old["host"].text().is_empty() && old["host"] != host && form["replace"] != old["host"] {
            return Err(Problem::conflict(
                "Confirm the saved address before replacing it.",
            ));
        }
        let mut job = Job::new(Op::Pair, obj!("host"=>host));
        if action == "denon" {
            let model = form["model"].text();
            if !(1..=80).contains(&model.len()) {
                return Err("Enter the receiver model.".into());
            }
            job.data.set("model", model);
        }
        if name == "shield" {
            let id = form["attempt"].text();
            if !(1..=64).contains(&id.len()) {
                return Err("Request a new code.".into());
            }
            job.data.set("configuration", self.settings.generation);
            job.data.set("owner", browser.id.as_str());
            job.data.set("attempt", id);
            if action == "shield-start" {
                job.op = Op::StartShield;
            } else {
                job.data.set("code", form["code"].text());
            }
        }
        self.begin(browser, name, job)
    }
    fn forget_device(&mut self, browser: &Browser, device: &str) -> Answer {
        if matches!(device, "discovery" | "cast") || !self.devices.contains_key(device) {
            return Err("Unknown equipment.".into());
        }
        if device == "denon" {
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
