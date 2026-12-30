//! Enrollment and discovery run on the same worker as switch observations.
//! Applying a proposal still requires the original owner and approval.
use super::*;
use crate::{
    config::roles::Roles,
    private::{
        Secret,
        account::{self, Enrollment, Proposal},
        take_field,
    },
};
use equipment::{Job, Op, Response};
const DEVICE: &str = "home_assistant";

pub(super) struct Setup {
    session: Arc<Mutex<Enrollment>>,
    owner: String,
    attempt: String,
    generation: u64,
}

fn current(roles: &Roles) -> Result<Json> {
    let doc = account::configuration(&Nvs, roles, false)?;
    if doc["origin"] == "" {
        return Ok(Json::object());
    }
    let mut links = json!({"origin":doc["origin"],"switches":{},"lighting_scenes":{}});
    for key in ["switches", "lighting_scenes"] {
        for (role, link) in doc[key].fields() {
            let id = link["entity_id"].text();
            if !id.is_empty() {
                links[key].set(role, id);
            }
        }
    }
    Ok(links)
}
fn proposal(form: &Json) -> Result<Json> {
    let mut links = json!({"switches":{}});
    for key in ["switches", "lighting_scenes"] {
        let Some(group) = form.get(key) else { continue };
        if !group.is_object() {
            return Err("Choose Home Assistant links.".into());
        }
        for (role, id) in group.fields() {
            links[key][role] = obj!("entity_id"=>id);
        }
    }
    Ok(links)
}
fn choices(session: &account::Verified, roles: &Roles) -> Result<Json> {
    let mut choices = Json::object();
    for item in session.choices() {
        let label = if item.name.is_empty() {
            &item.id
        } else {
            &item.name
        };
        choices[&item.id] = json!({"state":item.state,"label":label});
    }
    let links = current(roles)?;
    let mut assigned = Json::object();
    if links["origin"] == session.origin() {
        for key in ["switches", "lighting_scenes"] {
            for (role, id) in links[key].fields() {
                assigned[role] = id.clone();
            }
        }
    }
    let accessories: Vec<_> = roles
        .switches
        .iter()
        .filter(|s| !s.guarded)
        .map(|s| &s.id)
        .collect();
    let mut result = json!({"lighting":roles.lighting,"accessories":accessories});
    result["choices"] = choices;
    result["assigned"] = assigned;
    Ok(result)
}

impl Room {
    pub(super) fn assistant_config(&self) -> Json {
        let links =
            current(&self.settings.installed.model.plan.roles).unwrap_or_else(|_| Json::object());
        let Some(server) = media_clients::assistant::server(links["origin"].text(), true) else {
            return Json::object();
        };
        if !server.tls && !local(&server.host) {
            return Json::object();
        }
        links
    }
    pub(super) fn save_assistant(&mut self) -> Result<()> {
        self.enrollment = None;
        Media::sync();
        self.settings.changed();
        self.bind(DEVICE);
        self.observe(now());
        self.pending.refresh = true;
        self.settings.assistant_files(true)
    }
    pub(super) fn start_assistant(&mut self) -> Answer<()> {
        let model = self.settings.installed.model.clone();
        self.devices
            .insert(DEVICE, Link::start(DEVICE, model.clone())?);
        self.bind(DEVICE);
        self.settings.assistant_files(false)?;
        let files = &mut self.settings.media.files;
        let file = &files[account::LIVE];
        let token = &files[account::TOKEN_FILE];
        if file == account::render(&Nvs, &model.plan.roles, false)?.as_bytes()
            && token == account::TOKEN_TEMPLATE.as_bytes()
        {
            return Ok(());
        }
        // The emulated drive, like the real eject path, must clear a
        // submitted token even when enrollment is rejected.
        let file = file.clone();
        let mut token = Secret::new(mem::take(files.get_mut(account::TOKEN_FILE).unwrap()));
        if token.as_slice() == account::TOKEN_TEMPLATE.as_bytes() {
            token.clear();
        }
        self.settings.media.publish(BTreeMap::from([(
            account::TOKEN_FILE.into(),
            account::TOKEN_TEMPLATE.as_bytes().to_vec(),
        )]))?;
        let mut job = Job::new(Op::Usb, Json::Null);
        job.inspect = Some(Box::new(move || {
            let mut session = Enrollment::default();
            let Ok(file) = std::str::from_utf8(&file) else {
                return Response::failed("Invalid HA settings");
            };
            match session.stage_files(&Nvs, &model.plan.roles, file, &token) {
                Ok(Some(proposal)) => Response {
                    commit: Some(Box::new(move || session.apply(&Nvs, proposal))),
                    ..Response::default()
                },
                Ok(None) => Response::default(),
                Err(e) => Response::failed(e),
            }
        }));
        self.begin(&Browser::default(), DEVICE, job)?;
        Ok(())
    }
    pub(super) fn assistant_setup(
        &mut self,
        browser: &Browser,
        action: &str,
        mut form: Json,
    ) -> Answer {
        if action == "forget" {
            Enrollment::default()
                .apply(&Nvs, Proposal::Forget)
                .map_err(|_| "Cannot remove this account.")?;
            self.save_assistant()?;
            return Ok(self.dashboard(browser));
        }
        let token = take_field(&mut form, "token").unwrap_or_default();
        let address = form["origin"].text();
        let origin = address.strip_suffix('/').unwrap_or(address).to_owned();
        let saved = self.devices[DEVICE].config["origin"].text();
        if !saved.is_empty() && saved != origin && form["replace"] != saved {
            return Err(Problem::conflict(
                "Review the saved server before replacing it.",
            ));
        }
        let id = form["attempt"].text();
        if !(1..=64).contains(&id.len()) {
            return Err("Start pairing again.".into());
        }
        let model = self.settings.installed.model.clone();
        let mut job = Job::new(Op::Account, Json::Null);
        if action == "switches" {
            let state = Setup {
                session: Arc::default(),
                owner: browser.id.clone(),
                attempt: id.into(),
                generation: self.settings.generation,
            };
            let enrollment = state.session.clone();
            let allow = form["allow_http"].enabled();
            job.inspect = Some(Box::new(move || {
                let mut session = enrollment.lock().unwrap();
                match session
                    .connect(&Nvs, &origin, &token, allow)
                    .and_then(|verified| choices(verified, &model.plan.roles))
                {
                    Ok(data) => Response::data(data),
                    Err(e) => Response::failed(e),
                }
            }));
            let response = self.begin(browser, DEVICE, job)?;
            self.enrollment = Some(state);
            return Ok(response);
        }
        let setup = self
            .enrollment
            .as_ref()
            .filter(|s| {
                s.owner == browser.id && s.attempt == id && s.generation == self.settings.generation
            })
            .ok_or_else(|| Problem::conflict("Start pairing again."))?;
        let enrollment = setup.session.clone();
        let links = proposal(&form)?;
        let save = action == "assign";
        if save {
            job.op = Op::Assign;
        }
        job.inspect = Some(Box::new(move || {
            let mut session = enrollment.lock().unwrap();
            let Ok(verified) = session.refresh(&Nvs, &origin) else {
                return Response::failed("Check the selected server and try again.");
            };
            let Ok(selected) = verified.select(&Nvs, &model.plan.roles, links) else {
                return Response::failed("Check the selected devices in Home Assistant.");
            };
            if save {
                drop(session);
                return Response {
                    commit: Some(Box::new(move || {
                        enrollment
                            .lock()
                            .unwrap()
                            .apply(&Nvs, Proposal::Assign(selected))
                    })),
                    ..Response::default()
                };
            }
            let mut states = Json::object();
            for (role, entity) in selected.links() {
                if let Some(choice) = verified.choices().iter().find(|choice| choice.id == entity) {
                    states.set(role, choice.state.as_str());
                }
            }
            let mut result = Json::object();
            result["states"] = states;
            Response::data(result)
        }));
        self.begin(browser, DEVICE, job)
    }
}
