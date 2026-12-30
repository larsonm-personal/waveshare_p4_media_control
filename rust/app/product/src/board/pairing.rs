//! Setup answers carry opaque poll tickets. The device worker produces a
//! proposal and the room alone may accept it, once, on the original base.
mod forms;
use super::*;
use crate::admin::sdk::ticket;
use equipment::{Completion, Job, Op, Response};
use media_clients::denon::Input;
use puck_policy::{approval::Origin, dial::pairing::Effect, model::Row};

pub(super) struct Attempt {
    ticket: String,
    pub(super) device: String,
    pub(super) owner: String,
    approval: u64,
    op: Op,
    scope: Origin,
    pub(super) deadline: u64,
    on_dial: bool,
    // A completed browser result can be consumed exactly once by its owner.
    answer: Option<Result<Json>>,
}
impl Attempt {
    pub(super) fn pending(&self) -> bool {
        self.answer.is_none()
    }
}

fn sources(mut inputs: Json, scenes: &Json) -> Json {
    let mut rows = Vec::new();
    let mut other = Vec::new();
    for scene in scenes.entries() {
        let input = scene["input"].text();
        let mut row = obj!("label"=>scene["label"],"input"=>input);
        if let Some(expected) = Input::named(input)
            && let Some(items) = inputs.as_object_mut()
        {
            for (id, item) in items {
                if Input::named(id) == Some(expected) {
                    row["reported"] = item.clone();
                    item.set("used", true);
                }
            }
        }
        rows.push(row);
    }
    for (id, item) in inputs.fields() {
        if item.contains("used") {
            continue;
        }
        let mut row = item.clone();
        row.set("source", id);
        other.push(row);
    }
    json!({"scenes":rows,"other":other,"checked":reports::seconds()})
}

impl Room {
    pub(super) fn cancel_attempt(&mut self) {
        if let Some(a) = self.attempt.take()
            && a.pending()
        {
            self.review.cancel(a.approval);
        }
    }
    pub(super) fn expire_attempt(&mut self) {
        let Some(a) = self.attempt.take_if(|a| a.pending()) else {
            return;
        };
        self.review.cancel(a.approval);
        if a.device == "home_assistant" {
            self.enrollment = None;
        }
        self.bind(&a.device);
        self.complete_setup(a, Err("Pairing timed out.".into()), 0);
    }
    pub(super) fn end_setup(&mut self) {
        if self.setup_owner.is_empty() {
            return;
        }
        if self.candidate_window == self.window.id {
            self.candidates.clear();
            self.candidate_window = 0;
        }
        if let Some(a) = self
            .attempt
            .as_ref()
            .filter(|a| a.owner == self.setup_owner)
        {
            if a.on_dial {
                self.pending.pairing =
                    Some(PairReport::Failed("Setup closed. Search again.".into()));
            }
            if a.pending() {
                let name = a.device.clone();
                self.bind(&name);
            }
            self.cancel_attempt();
        }
        self.review.close(self.window.id);
        self.window = Default::default();
        if self.shield_prompt {
            self.bind("shield");
        }
        self.enrollment = None;
        self.setup_owner.clear();
        self.cursor.authorized();
    }
    pub(super) fn begin(&mut self, browser: &Browser, name: &str, mut job: Job) -> Answer {
        if !self.watch {
            return Err("Resume room updates first.".into());
        }
        if self.attempt.as_ref().is_some_and(|a| a.pending()) {
            return Err(Problem::conflict(
                "Finish the current setup or cancel it first.",
            ));
        }
        let busy = || Problem::conflict("Device busy or unavailable.");
        let link = self.devices.get(name).ok_or_else(busy)?;
        let scope = if matches!(job.op, Op::Inputs | Op::Picture) {
            Origin::Read
        } else if browser.id.is_empty() {
            Origin::Local
        } else if self.window.id != 0 && browser.setup && browser.id == self.setup_owner {
            Origin::Browser(self.window.id)
        } else {
            return Err(Problem::new(
                "Confirm the Webmin password to change equipment.",
                403,
            ));
        };
        let grant = self
            .review
            .begin(now(), scope, self.settings.generation)
            .ok_or_else(|| Problem::conflict("Approval expired."))?;
        job.approval = grant.id;
        job.expires = grant.deadline;
        let op = job.op;
        if link.worker.submit(job).is_err() {
            self.review.cancel(grant.id);
            return Err(busy());
        }
        if op == Op::StartShield {
            self.shield_prompt = true;
        }
        let key = ticket::<12>();
        self.attempt = Some(Attempt {
            ticket: key.clone(),
            device: name.into(),
            op,
            owner: browser.id.clone(),
            scope,
            on_dial: browser.on_dial,
            approval: grant.id,
            deadline: grant.deadline,
            answer: None,
        });
        Ok(obj!("operation"=>key))
    }
    pub(super) fn poll(&mut self, browser: &Browser, form: &Json) -> Answer {
        let a = self
            .attempt
            .as_mut()
            .filter(|a| !a.on_dial && browser.id == a.owner && form["ticket"] == a.ticket.as_str())
            .ok_or_else(|| Problem::conflict("Operation ended."))?;
        let Some(reply) = a.answer.take() else {
            return Ok(obj!("operation"=>a.ticket));
        };
        self.attempt = None;
        let value = reply?;
        if value.is_null() {
            Ok(self.dashboard(browser))
        } else {
            Ok(value)
        }
    }

    fn install_pairing(&mut self, name: &str, profile: Json) -> Answer<()> {
        if name == "denon"
            && self.settings.saved.has(name)
            && self.settings.saved.get(name) != profile
        {
            self.clear_ceiling()?;
        }
        self.settings.saved.save(&Nvs, name, profile)?;
        Media::sync();
        self.settings.changed();

        self.bind(name);
        Ok(())
    }

    fn accept(&mut self, request: &Attempt, reply: Response) -> Result<Json> {
        const FAILED: &str = "Could not finish device setup.";
        if !reply.error.is_empty() {
            return Err(reply.error);
        }
        match request.op {
            Op::Assign | Op::Usb => {
                if let Some(commit) = reply.commit {
                    commit()
                        .and_then(|_| self.save_assistant())
                        .map_err(|_| FAILED)?;
                }
                Ok(Json::Null)
            }
            Op::Pair => {
                let profile = reply.save.ok_or(FAILED)?;
                self.install_pairing(&request.device, profile)
                    .map_err(|_| FAILED)?;
                Ok(Json::Null)
            }
            Op::Inputs => {
                if reply.value.fields().next().is_none() {
                    return Err("Receiver did not return its input list.".into());
                }
                Ok(sources(reply.value, &self.settings.wheel()["scenes"]))
            }
            Op::Picture => Ok(json!({
                "tv":reply.value["source"],
                "receiver":{"input":self.readings["denon"]["input"].text()},
                "settings":reply.value["settings"],
                "session":self.settings.revision(),
                "checked":reports::seconds()
            })),
            _ => Ok(reply.value),
        }
    }
    fn clear_ceiling(&mut self) -> Answer<()> {
        let mut wheel = self.settings.wheel().clone();
        wheel["volume_ceiling_db"] = Json::Null;
        self.settings.apply(&wheel, Default::default())?;
        self.configure()
    }
    pub(super) fn received(&mut self, name: &str, done: Completion) {
        let Some(a) = self.attempt.take_if(|a| {
            a.pending()
                && a.device == name
                && a.op == done.job.op
                && a.approval == done.job.approval
        }) else {
            return;
        };
        let window = match a.scope {
            Origin::Browser(id) if id != self.window.id || a.owner != self.setup_owner => {
                self.attempt = Some(a);
                return self.expire_attempt();
            }
            Origin::Browser(id) => id,
            _ => 0,
        };
        let result = if self
            .review
            .finish(now(), a.approval, a.scope, self.settings.generation)
            .is_none()
        {
            if name == "home_assistant" {
                self.enrollment = None;
            }
            self.bind(name);
            Err("Approval expired. Check settings and try again.".into())
        } else {
            self.accept(&a, done.response)
        };
        self.complete_setup(a, result, window);
    }

    fn complete_setup(&mut self, mut attempt: Attempt, result: Result<Json>, window: u64) {
        if attempt.op == Op::Usb {
            if let Err(error) = result {
                self.settings.warning = error;
            }
        } else if attempt.on_dial {
            self.pending.pairing = Some(match result {
                Err(error) => PairReport::Failed(error),
                Ok(devices) if attempt.op == Op::Discover => self.found_devices(&devices, window),
                Ok(_) => PairReport::Saved,
            });
        } else {
            attempt.answer = Some(result);
            self.attempt = Some(attempt);
        }
    }
    fn found_devices(&mut self, result: &Json, window: u64) -> PairReport {
        self.candidate_base = self.settings.generation;
        self.candidate_window = window;
        let mut found = Vec::new();
        for row in result["devices"].entries() {
            let Some((_, last)) = row["host"].text().rsplit_once('.') else {
                continue;
            };
            let id = ticket::<6>();
            let note = format!("IP ending in .{last}");
            found.push(Row {
                id: id.clone(),
                ..Row::new(row["name"].text(), &note, true)
            });
            self.candidates.insert(id, row.clone());
        }
        PairReport::Matches(found)
    }

    pub(super) fn pairing(&mut self, request: live::PairChoice, browser: bool) {
        let _span = timing::Span::new("pair");
        if let Err(e) = self.dial_pair(request, browser) {
            self.pending.pairing = Some(PairReport::Failed(e.message));
        }
    }
    fn dial_pair(&mut self, request: live::PairChoice, browser: bool) -> Answer<()> {
        let device = request.device;
        match request.effect {
            Effect::Cancel => {
                self.candidates.clear();
                self.pending.pairing = None;
                if let Some(a) = self.attempt.as_ref().filter(|a| a.on_dial) {
                    let name = a.device.clone();
                    self.bind(&name);
                    self.cancel_attempt();
                }
                return Ok(());
            }
            Effect::Form => {
                self.open_form = device.into();
                return Ok(());
            }
            _ => {}
        }
        if browser && (self.window.id == 0 || self.control_browser != self.setup_owner) {
            return Err(Problem::new("Unlock setup first.", 403));
        }
        let user = Browser {
            id: if browser {
                self.control_browser.clone()
            } else {
                String::new()
            },
            setup: true,
            on_dial: true,
        };
        if request.effect == Effect::Find {
            self.candidates.clear();
            self.settings_api(&user, "discover", obj!("device"=>device))?;
        } else if request.effect == Effect::Connect {
            let row = self
                .candidates
                .remove(&request.id)
                .filter(|r| {
                    r["device"] == device
                        && self.candidate_base == self.settings.generation
                        && (self.candidate_window == 0 || self.candidate_window == self.window.id)
                })
                .ok_or("Search again.")?;
            let old = self.settings.saved.get(device);
            if !old["host"].text().is_empty() && row["host"] != old["host"] {
                return Err("Review change in Webmin.".into());
            }
            self.settings_api(&user, device, row)?;
        }
        Ok(())
    }
}
