use crate::{Check, Driver, Job, Op, Response, Sample, prelude::*};
use assistant_client::{Choices, Outcome as Status};
use media_transport::now;
use puck_policy::assistant::Observation;
use puck_policy::scene::Power;
use puck_profiles::Subscription;
use puck_profiles::account::{Access, BoundSwitch, SwitchClient};
use puck_room::device::{Order, Outcome};
use std::sync::Arc;

pub struct Assistant<S> {
    store: S,
    client: Option<SwitchClient>,
    poll_at: u64,
}

fn delivery(status: Status) -> Outcome {
    match status {
        Status::Ok => Outcome::Sent,
        Status::Retry => Outcome::Uncertain,
        _ => Outcome::Blocked,
    }
}

fn catalog(store: &impl Access, client: &mut SwitchClient, entity: Option<&str>) -> Result<Json> {
    let Some(entity) = entity else {
        let token = client
            .account
            .unlock(store)
            .map_err(|_| "Check the Home Assistant token.")?;
        let list = store.lookup(&client.account.origin, &token, Choices::Emitters)?;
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
        .commands(store, entity)
        .ok_or("Check the Home Assistant emitter and access.")?;
    catalog_response(entity, reply)
}

fn catalog_response(entity: &str, reply: media_transport::http::Response) -> Result<Json> {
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

impl<S: Access> Assistant<S> {
    pub fn new(store: S) -> Self {
        Self {
            store,
            client: None,
            poll_at: 0,
        }
    }

    fn read(&mut self, sample: &mut Sample, slot: usize, link: &BoundSwitch) -> bool {
        let Some(client) = &mut self.client else {
            return false;
        };
        let started = now();
        let reply = client.read(&self.store, &link.entity);
        sample.received = now();
        let power = match &reply {
            Ok(reading) if reading.state == "on" => Power::On,
            Ok(reading) if reading.state == "off" => Power::Off,
            _ => Power::Unknown,
        };
        let item = Observation {
            started,
            received: sample.received,
            power,
            slot: slot as u32,
            source: 0,
        };
        let switches = &mut sample.assistant_mut().switches;
        match switches.binary_search_by_key(&item.slot, |s| s.slot) {
            Ok(i) => switches[i] = item,
            Err(i) => switches.insert(i, item),
        }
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
        let account = Arc::clone(&client.account);
        sample.sampled = now();
        sample
            .assistant_mut()
            .lighting
            .get_or_insert_with(|| account.lighting.keys().cloned().collect());
        for (slot, link) in account.switches.iter().enumerate() {
            let Some(link) = link else { continue };
            if check.cancelled() {
                return;
            }
            if check.waiting() {
                self.poll_at = now();
                return;
            }
            if !self.read(sample, slot, link) {
                return;
            }
        }
        self.poll_at = now() + 2500;
    }
    fn targeted(&mut self, sample: &mut Sample, role: &str) {
        let Some(client) = &self.client else { return };
        let account = Arc::clone(&client.account);
        if let Some((slot, link)) = account.switch(role) {
            sample.sampled = now();
            if self.read(sample, slot, link) && self.poll_at == 0 {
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
                delivery(client.ir(&self.store, &ir.destination, &ir.group, &ir.command))
            }
            Order::Light(role) => match delivery(client.activate_scene(&self.store, role)) {
                Outcome::Sent => Outcome::Accepted,
                Outcome::Blocked => Outcome::Refused,
                other => other,
            },
            Order::Check(role) if client.account.switch(role).is_some() => Outcome::Checked,
            Order::Outlet(role, on) => {
                let account = Arc::clone(&client.account);
                let Some((_, link)) = account.switch(role) else {
                    return Outcome::Blocked;
                };
                delivery(client.write(&self.store, &link.entity, *on))
            }
            _ => Outcome::Blocked,
        }
    }
}
impl<S: Access> Driver for Assistant<S> {
    fn reset(&mut self, subscription: &Subscription) {
        self.client = None;
        self.poll_at = 0;
        if let Subscription::Assistant(account) = subscription
            && let Ok(client) = account.connect(&self.store)
        {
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
        if let Op::Enroll(request) = &job.op {
            return request.inspect(&self.store);
        }
        if let Op::Catalog(entity) = &job.op {
            let Some(client) = &mut self.client else {
                return Response::failed("Connect Home Assistant first.");
            };
            return match catalog(&self.store, client, entity.as_deref()) {
                Ok(data) => Response::public(data),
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
            let status = if matches!(job.op, Op::Guard) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use media_transport::http;

    fn commands(value: Json) -> Result<Json> {
        catalog_response(
            "remote.closet",
            http::Response {
                status: 200,
                body: json!({"service_response":value}).to_string().into_bytes(),
            },
        )
    }

    #[test]
    fn expose_the_requested_remote_and_only_public_catalog_fields() {
        let public = json!({
            "entity_id":"remote.closet", "ha_version":"1",
            "unavailable":false, "devices":{"disc":["open", "eject"]}
        });
        let mut response = public.clone();
        response["other"] = "internal".into();
        assert_eq!(commands(response).unwrap(), public);
        for (key, value) in [
            ("entity_id", json!("remote.other")),
            ("devices", json!({"disc":["open", 1]})),
            ("unavailable", json!("false")),
        ] {
            let mut invalid = public.clone();
            invalid[key] = value;
            assert!(commands(invalid).is_err());
        }
        for status in [400, 401, 404, 503] {
            assert!(
                catalog_response(
                    "remote.closet",
                    http::Response {
                        status,
                        body: Vec::new(),
                    }
                )
                .is_err()
            );
        }
    }
}
