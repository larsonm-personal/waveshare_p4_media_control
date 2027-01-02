mod poll;
use crate::{Check, Driver, Job, Op, Response, Sample, prelude::*};
use assistant_client::{Failure, Outcome as Status, RequestError};
use media_transport::now;
use poll::Poll;
use puck_config::settings::learned_name;
use puck_policy::assistant::Observation;
use puck_policy::scene::Power;
use puck_profiles::Subscription;
use puck_profiles::account::{Access, BoundSwitch, SwitchClient};
use puck_room::device::{Order, Outcome};
use std::sync::Arc;

pub struct Assistant<S> {
    store: S,
    client: Option<SwitchClient>,
    poll: Poll,
}

fn catalog_failure(poll: &mut Poll, error: RequestError, commands: bool) -> String {
    use RequestError::{Response, Transport};
    // A missing integration or invalid command list says nothing about
    // switch access. Account refusals and cooldowns apply to every role.
    if commands && matches!(error, Response(Failure::Http(400 | 404))) {
        return "Install or update puck_ir to list keys.".into();
    }
    poll.suspend_account(now(), error.issue());
    match error {
        Response(Failure::Http(401)) => "Check the Home Assistant token, then tap Refresh.",
        Response(Failure::Http(403)) => {
            "Home Assistant denied access. Restore access and tap Refresh."
        }
        Response(Failure::Http(429)) => "Too many requests. Please try again later.",
        Transport(media_transport::http::Error::Certificate) => "Check the certificate and clock.",
        Transport(media_transport::http::Error::Large) if !commands => "State list too large",
        RequestError::Entity(reason) => reason,
        _ if commands => "Home Assistant could not list IR keys.",
        _ => "Home Assistant could not list emitters.",
    }
    .into()
}

fn catalog(
    store: &impl Access,
    client: &mut SwitchClient,
    poll: &mut Poll,
    entity: Option<&str>,
) -> Result<Json> {
    let Some(entity) = entity else {
        let list = client
            .emitters(store)
            .map_err(|e| catalog_failure(poll, e, false))?;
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
    let body = client
        .commands(store, entity)
        .map_err(|e| catalog_failure(poll, e, true))?;
    catalog_response(entity, body)
}

fn catalog_response(entity: &str, body: Vec<u8>) -> Result<Json> {
    let mut doc = Json::parse(body).ok_or("Home Assistant returned an invalid IR list.")?;
    let data = doc
        .get_mut("service_response")
        .filter(|v| v.is_object())
        .ok_or("Home Assistant returned an invalid IR list.")?;
    if let Some(error) = data.get("error") {
        let reason = match error.text() {
            "denied" => "This account cannot control the selected IR emitter.",
            "not_emitter" => "Home Assistant does not list this ID as an IR emitter.",
            "no_pack" => "No IR keys are configured for this emitter.",
            _ => "Home Assistant could not list IR keys.",
        };
        return Err(reason.into());
    }
    if data["entity_id"] != entity
        || !data["devices"].is_object()
        || data["ha_version"].text().trim().is_empty()
        || !data["unavailable"].is_boolean()
    {
        return Err("Check the configured IR emitter.".into());
    }
    for (device, keys) in data["devices"].fields() {
        if learned_name(device).is_err()
            || !keys.is_array()
            || keys
                .entries()
                .iter()
                .any(|key| learned_name(key.text()).is_err())
        {
            return Err("Check the device and key names in the puck_ir file.".into());
        }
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
            poll: Poll::default(),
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
        sample.assistant_mut().record(item);
        let keep_going = self
            .poll
            .observe(slot, sample.received, reply.err().map(|e| e.issue()));
        self.report_access(sample);
        keep_going
    }

    fn report_access(&mut self, sample: &mut Sample) {
        if self.poll.parked.is_some() || self.poll.pause.is_some() {
            sample.assistant_mut().off.clear();
        }
        if let Some(message) = self.poll.parked {
            if let Some(client) = &mut self.client {
                client.disconnect();
            }
            *sample = Sample::failed(message);
        } else {
            let observed = sample.assistant_mut();
            observed.notice = self.poll.notice();
            observed.paused = self.poll.pause.is_some();
        }
    }

    fn observe(&mut self, sample: &mut Sample, check: &Check) {
        let Some(client) = &self.client else { return };
        let account = Arc::clone(&client.account);
        sample.sampled = now();
        sample
            .assistant_mut()
            .lighting
            .get_or_insert_with(|| account.lighting.keys().cloned().collect());
        let start = self.poll.cursor;
        for offset in 0..account.switches.len() {
            let slot = (start + offset) % account.switches.len();
            let Some(link) = &account.switches[slot] else {
                continue;
            };
            if !self.poll.due(slot, now()) {
                continue;
            }
            if check.cancelled() {
                return;
            }
            if check.waiting() {
                self.poll.resume_at(slot, now());
                return;
            }
            if !self.read(sample, slot, link) {
                return;
            }
        }
        self.poll.finish(now());
    }
    fn targeted(&mut self, sample: &mut Sample, role: &str) {
        let Some(client) = &self.client else { return };
        let account = Arc::clone(&client.account);
        if let Some((slot, link)) = account.switch(role) {
            sample.sampled = now();
            self.read(sample, slot, link);
        }
    }
    fn press(&mut self, order: &Order, sample: &mut Sample, allowed: &dyn Fn() -> bool) -> Outcome {
        let Some(client) = &mut self.client else {
            return Outcome::Blocked;
        };
        let status = match order {
            Order::Infrared(ir) | Order::DiscPlayer(_, ir) | Order::RokuPlayer(_, ir) => client.ir(
                &self.store,
                &ir.destination,
                &ir.group,
                &ir.command,
                allowed,
            ),
            Order::Light(role) => client.activate_scene(&self.store, role, allowed),
            Order::Check(role) if client.account.switch(role).is_some() => return Outcome::Checked,
            Order::Outlet(role, on) => {
                let account = Arc::clone(&client.account);
                let Some((slot, link)) = account.switch(role) else {
                    return Outcome::Blocked;
                };
                if *on {
                    sample.assistant_mut().off.revoke(slot as u32);
                }
                client.write(&self.store, &link.entity, *on, allowed)
            }
            _ => return Outcome::Blocked,
        };
        let result = match status {
            Ok(()) => Outcome::Sent,
            // Local cancellation is neither an HA refusal nor a lost reply.
            Err(assistant_client::RequestError::Transport(
                media_transport::http::Error::Cancelled,
            )) => return Outcome::Blocked,
            Err(error) if self.poll.suspend_account(now(), error.issue()) => {
                self.report_access(sample);
                Outcome::Blocked
            }
            Err(error) if error.outcome() == Status::Retry => Outcome::Uncertain,
            Err(_) => Outcome::Blocked,
        };
        match (order, result) {
            (Order::Light(_), Outcome::Sent) => Outcome::Accepted,
            (Order::Light(_), Outcome::Blocked) => Outcome::Refused,
            (_, result) => result,
        }
    }
}
impl<S: Access> Driver for Assistant<S> {
    fn reset(&mut self, subscription: &Subscription) {
        self.client = None;
        self.poll = Poll::default();
        if let Subscription::Assistant(account) = subscription
            && let Ok(client) = account.connect(&self.store)
        {
            self.poll.init(client.account.switches.len(), now());
            self.client = Some(client);
        }
    }
    fn period(&self) -> u32 {
        self.poll.delay(now())
    }
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response {
        if let Op::Enroll(request) = &job.op {
            return request.inspect(&self.store);
        }
        if self.client.is_none() || check.cancelled() || job.expired(now()) {
            return Response::default();
        }
        if !self.poll.allowed(now(), check.manual) {
            return Response::failed("Wait for Home Assistant access and a fresh reading.");
        }
        if let Op::Catalog(entity) = &job.op {
            let Some(client) = &mut self.client else {
                return Response::failed("Connect Home Assistant first.");
            };
            let result = catalog(&self.store, client, &mut self.poll, entity.as_deref());
            if self.poll.parked.is_some() || self.poll.pause.is_some() {
                self.report_access(sample);
            }
            return match result {
                Ok(data) => Response::public(data),
                Err(e) => Response::failed(e),
            };
        }
        if matches!(job.op, Op::Send | Op::Guard) {
            let Some(order) = job.order() else {
                return Response::default();
            };
            let status = if matches!(job.op, Op::Guard) {
                Outcome::Checked
            } else {
                self.press(order, sample, &|| !check.cancelled() && !job.expired(now()))
            };
            if !check.cancelled()
                && self.poll.parked.is_none()
                && self.poll.pause.is_none()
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

    fn commands(value: Json) -> Result<Json> {
        catalog_response(
            "infrared.closet",
            json!({"service_response":value}).to_string().into_bytes(),
        )
    }

    #[test]
    fn expose_the_requested_remote_and_only_public_catalog_fields() {
        let public = json!({
            "entity_id":"infrared.closet", "ha_version":"1",
            "unavailable":false, "devices":{"disc":["open", "eject"]}
        });
        let mut response = public.clone();
        response["other"] = "internal".into();
        assert_eq!(commands(response).unwrap(), public);
        for (key, value) in [
            ("entity_id", json!("infrared.other")),
            ("devices", json!({"disc":["open", 1]})),
            ("unavailable", json!("false")),
        ] {
            let mut invalid = public.clone();
            invalid[key] = value;
            assert!(commands(invalid).is_err());
        }
    }

    #[test]
    fn distinguish_token_permissions_and_adapter_failures() {
        for (status, hint) in [
            (400, "puck_ir"),
            (401, "token"),
            (403, "denied access"),
            (404, "puck_ir"),
            (429, "try again later"),
            (503, "Home Assistant"),
        ] {
            let mut poll = Poll::default();
            let error = catalog_failure(
                &mut poll,
                RequestError::Response(Failure::Http(status)),
                true,
            );
            assert_eq!(poll.parked.is_some(), matches!(status, 401 | 403));
            assert_eq!(poll.pause.is_some(), status == 429);
            assert!(error.contains(hint), "{status}: {error}");
        }
        let mut poll = Poll::default();
        catalog_failure(
            &mut poll,
            RequestError::Transport(media_transport::http::Error::Certificate),
            false,
        );
        assert!(poll.pause.is_some());
        for (error, hint) in [
            ("denied", "cannot control"),
            ("not_emitter", "does not list"),
            ("no_pack", "No IR keys"),
            ("private detail", "could not list"),
        ] {
            // Never expose a list that arrived alongside an adapter error.
            let reply = json!({"entity_id":"infrared.closet", "ha_version":"2026.12",
                "unavailable":false, "devices":{"disc":["open"]}, "error":error});
            let reason = commands(reply).unwrap_err();
            assert!(reason.contains(hint), "{error}: {reason}");
            assert!(!reason.contains("private"));
        }
    }

    #[test]
    fn offer_only_names_that_can_be_saved_in_a_handset() {
        let mut reply = json!({"entity_id":"infrared.closet", "ha_version":"2026.12.1",
            "unavailable":true, "devices":{"Blu-ray 1":["Play.Pause", "A".repeat(64)]}});
        assert_eq!(commands(reply.clone()).unwrap(), reply);
        for name in [
            "",
            " lead",
            "tail ",
            "bad/key",
            "line\nbreak",
            &"a".repeat(65),
        ] {
            for devices in [json!({(name):["play"]}), json!({"disc":["play",name]})] {
                reply["devices"] = devices;
                assert!(commands(reply.clone()).is_err(), "{name:?}");
            }
        }
        reply["devices"] = json!({});
        assert_eq!(commands(reply.clone()).unwrap(), reply);
        reply["ha_version"] = json!("");
        assert!(commands(reply).is_err());
    }
}
