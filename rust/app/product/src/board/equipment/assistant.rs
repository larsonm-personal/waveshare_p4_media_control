use super::*;
use crate::{
    config::Config,
    private::account::{Access, Account, SwitchClient},
};
use media_clients::assistant::{Choices, Outcome as Status};
use puck_policy::scene::Power;

pub(super) struct Assistant {
    cfg: Arc<Config>,
    client: Option<SwitchClient>,
    links: Json,
    poll_at: u64,
}

fn delivery(status: Status) -> Outcome {
    match status {
        Status::Ok => Outcome::Sent,
        Status::Retry => Outcome::Uncertain,
        _ => Outcome::Blocked,
    }
}

fn catalog(client: &mut SwitchClient, request: &Json) -> Result<Json> {
    let Some(entity) = request["entity_id"].as_str() else {
        let token = client
            .account
            .unlock(&Nvs)
            .map_err(|_| "Check the Home Assistant token.")?;
        let list = Nvs.lookup(&client.account.origin, &token, Choices::Emitters)?;
        let mut out = Json::object();
        for item in list {
            let label = if item.name.is_empty() {
                &item.id
            } else {
                &item.name
            };
            out[&item.id] = json!({"label":label,"unavailable":item.state=="unavailable"});
        }
        return Ok(out);
    };
    let reply = client
        .commands(&Nvs, entity)
        .ok_or("Check the Home Assistant emitter and access.")?;
    match reply.status {
        200 => {}
        400 | 404 => return Err("Install or update puck_ir to list keys.".into()),
        _ => return Err("Check the Home Assistant emitter and access.".into()),
    }
    let mut doc = Json::parse(reply.body).ok_or("Home Assistant returned an invalid IR list.")?;
    let data = doc
        .get_mut("service_response")
        .filter(|v| v.is_object())
        .ok_or("Home Assistant returned an invalid IR list.")?;
    if data["error"] == "no_pack" {
        return Err("No IR keys are configured for this emitter.".into());
    }
    if data["entity_id"] != entity
        || !data["devices"].is_object()
        || !data["ha_version"].is_string()
        || !data["unavailable"].is_boolean()
    {
        return Err("Check the configured IR emitter.".into());
    }
    if !data["devices"]
        .fields()
        .all(|(_, v)| v.is_array() && v.entries().iter().all(Json::is_string))
    {
        return Err("Check the installed IR key names.".into());
    }
    // Only these fields may leave the worker. Never send unrelated
    // entity states from the service response to a browser.
    let mut result = Json::object();
    for key in ["entity_id", "devices", "ha_version", "unavailable"] {
        result[key] = data[key].take();
    }
    Ok(result)
}

impl Assistant {
    pub fn new(cfg: Arc<Config>) -> Self {
        Self {
            cfg,
            client: None,
            links: Json::Null,
            poll_at: 0,
        }
    }
    fn read(&mut self, sample: &mut Sample, slot: usize) -> bool {
        let role = &self.cfg.switches()[slot].id;
        let Some(client) = &mut self.client else {
            return false;
        };
        let started = now();
        let reply = client.read(&Nvs, self.links[role].text());
        sample.received = now();
        let (state, power) = match &reply {
            Ok(reading) if reading.state == "on" => ("on", Power::On),
            Ok(reading) if reading.state == "off" => ("off", Power::Off),
            _ => ("unavailable", Power::Unknown),
        };
        let item = Observation {
            started,
            received: sample.received,
            power,
            slot: slot as u32,
            source: 0,
        };
        match sample.switches.binary_search_by_key(&item.slot, |s| s.slot) {
            Ok(i) => sample.switches[i] = item,
            Err(i) => sample.switches.insert(i, item),
        }
        sample.value[role] = obj!("state" => state);
        let Err(error) = reply else { return true };
        match error.outcome() {
            Status::StopSession => self.poll_at = 0,
            Status::Retry => self.poll_at = sample.received + 8000,
            _ => return true,
        }
        false
    }
    fn observe(&mut self, sample: &mut Sample, check: &Check) {
        let Some(client) = &self.client else { return };
        sample.sampled = now();
        sample.keys = Json::Array(
            client
                .account
                .lighting
                .keys()
                .cloned()
                .map(Json::String)
                .collect(),
        );
        for slot in 0..self.cfg.switches().len() {
            if check.cancelled() {
                return;
            }
            if check.waiting() {
                self.poll_at = now();
                return;
            }
            if self.links.contains(&self.cfg.switches()[slot].id) && !self.read(sample, slot) {
                return;
            }
        }
        self.poll_at = now() + 2500;
    }
    fn targeted(&mut self, sample: &mut Sample, role: &str) {
        if !self.links.contains(role) {
            return;
        }
        if let Some(slot) = self.cfg.switches().iter().position(|s| s.id == role) {
            sample.sampled = now();
            if self.read(sample, slot) && self.poll_at == 0 {
                self.poll_at = now() + 2500;
            }
        }
    }
    fn press(&mut self, order: &Order) -> Outcome {
        let Some(client) = &mut self.client else {
            return Outcome::Blocked;
        };
        match order {
            Order::Infrared(ir) | Order::DiscPlayer(_, ir) | Order::RokuPlayer(_, ir) => {
                delivery(client.ir(&Nvs, &ir.destination, &ir.group, &ir.command))
            }
            Order::Light(role) => match delivery(client.activate_scene(&Nvs, role)) {
                Outcome::Sent => Outcome::Accepted,
                Outcome::Blocked => Outcome::Refused,
                other => other,
            },
            Order::Check(role) if self.links.contains(role) => Outcome::Checked,
            Order::Outlet(role, on) if self.links.contains(role) => {
                delivery(client.write(&Nvs, self.links[role].text(), *on))
            }
            _ => Outcome::Blocked,
        }
    }
}
impl Driver for Assistant {
    fn reset(&mut self, config: &Json) {
        self.client = None;
        self.poll_at = 0;
        self.links = Json::Null;
        if let Some(origin) = config["origin"].as_str()
            && let Ok(Some(account)) = Account::load(&Nvs, &self.cfg.plan.roles)
            && account.origin == origin
            && let Ok(client) = account.connect(&Nvs)
        {
            self.links = config["switches"].clone();
            self.client = Some(client);
            self.poll_at = now();
        }
    }
    fn period(&self) -> u32 {
        if self.poll_at == 0 {
            0
        } else {
            self.poll_at.saturating_sub(now()).max(1) as u32
        }
    }
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response {
        if job.op == Op::Catalog {
            let Some(client) = &mut self.client else {
                return Response::failed("Connect Home Assistant first.");
            };
            return match catalog(client, &job.data) {
                Ok(data) => Response::data(data),
                Err(e) => Response::failed(e),
            };
        }
        if self.client.is_none() || check.cancelled() || job.expired(now()) {
            return Response::default();
        }
        if matches!(job.op, Op::Send | Op::Guard) {
            let Some(order) = job.order() else {
                return Response::default();
            };
            let status = if job.op == Op::Guard {
                Outcome::Checked
            } else {
                self.press(order)
            };
            if !check.cancelled()
                && let Order::Outlet(role, _) | Order::Check(role) = order
            {
                self.targeted(sample, role);
            }
            return Response::status(status);
        }
        self.observe(sample, check);
        Response::default()
    }
}
