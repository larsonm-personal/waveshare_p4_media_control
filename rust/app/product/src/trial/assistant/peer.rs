use super::*;
use crate::{
    admin::sdk::{Interface, Request},
    trial::memory::SWITCHES,
};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const IDS: [&str; 4] = [
    "switch.rack_left",
    "switch.rack_right",
    "switch.reading_lamp",
    "light.ceiling",
];
const LABELS: [&str; 4] = ["Media rack", "Media rack", "Reading lamp", "Ceiling"];
const TOKEN: &str = concat!(
    "Bearer offline-ha-test-only.",
    "0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij"
);
static LOST: AtomicBool = AtomicBool::new(false);
static DELAY: AtomicBool = AtomicBool::new(false);
static REVOKED: AtomicBool = AtomicBool::new(false);
static DENY: AtomicBool = AtomicBool::new(false);
pub fn lose_reply() {
    LOST.store(true, Relaxed);
}
pub fn delay() {
    DELAY.store(true, Relaxed);
}
pub fn revoke() {
    REVOKED.store(true, Relaxed);
}
pub fn reject_lighting() {
    DENY.store(true, Relaxed);
}
fn state(i: usize) -> Json {
    let on = SWITCHES.load(Relaxed) & (1 << i) != 0;
    json!({"entity_id":IDS[i],"state":if on{"on"}else{"off"},"attributes":{"friendly_name":LABELS[i]}})
}
pub fn start(actions: bool) -> Result<Server> {
    portal::network()?;
    let mut delayed = None;
    Server::start(8444, Interface::Loopback, portal::identity(), move |r| {
        serve(r, &mut delayed, actions)
    })
}
fn serve(req: &mut Request<'_>, delayed: &mut Option<(usize, Json)>, actions: bool) -> bool {
    if REVOKED.load(Relaxed) || req.header(c"Authorization") != TOKEN {
        println!("OTA test HA authorization refused");
        return req.json(401, &Json::object());
    }
    if !req.post {
        if req.path == "/api/states" {
            println!("OTA test HA discovery");
            let mut data = (0..IDS.len()).map(state).collect::<Vec<_>>();
            data.push(json!({"entity_id":"switch.cabinet","state":"unavailable","attributes":{}}));
            data.push(json!({"entity_id":"scene.movie_lights","state":"unknown","attributes":{"friendly_name":"Movie lights"}}));
            data.push(json!({"entity_id":"scene.cleaning","state":"unavailable"}));
            return req.json(200, &Json::Array(data));
        }
        if let Some(id) = req.path.strip_prefix("/api/states/")
            && let Some(i) = IDS.iter().position(|s| *s == id)
        {
            if delayed.as_ref().is_some_and(|(index, _)| *index == i) {
                println!("OTA test returned previous switch state");
                return req.json(200, &delayed.take().unwrap().1);
            }
            return req.json(200, &state(i));
        }
    } else if actions {
        let Some(body) = req.body(160).and_then(|bytes| Json::parse(&bytes)) else {
            return false;
        };
        if req.path == "/api/services/scene/turn_on"
            && body == json!({"entity_id":"scene.movie_lights"})
        {
            if DENY.swap(false, Relaxed) {
                println!("OTA test lighting authorization refused");
                return req.json(403, &Json::object());
            }
            SWITCHES.fetch_and(!(1 << 3), Relaxed);
            println!("OTA test lighting activated");
        } else if let Some(i) = IDS.iter().position(|id| body == json!({"entity_id":id})) {
            let prefix = if i == 3 {
                "/api/services/light/"
            } else {
                "/api/services/switch/"
            };
            let on = match req.path.strip_prefix(prefix) {
                Some("turn_on") => true,
                Some("turn_off") => false,
                _ => return req.json(404, &Json::object()),
            };
            if DELAY.swap(false, Relaxed) {
                *delayed = Some((i, state(i)));
            }
            if on {
                SWITCHES.fetch_or(1 << i, Relaxed);
            } else {
                SWITCHES.fetch_and(!(1 << i), Relaxed);
            }
            println!(
                "OTA test-outlet {} {}",
                i + 1,
                if on { "on" } else { "off" }
            );
        } else {
            return req.json(404, &Json::object());
        }
        return !LOST.swap(false, Relaxed) && req.json(200, &Json::array());
    }
    req.json(404, &Json::object())
}
