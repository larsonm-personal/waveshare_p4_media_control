//! First-contact listener. No dashboard dispatch, station cookie, device
//! inventory or household credentials can be read through this service.
use super::{
    sdk::{Interface, Request, Server},
    web::PORT,
};
use crate::{platform::random, prelude::*};
use player_clients::Identity;
use puck_policy::network::Station;
use puck_profiles::{
    Secret,
    wifi::{
        self, Settings,
        setup::{Session, View},
    },
};
use puck_webmin::{Answer, Problem};
use std::sync::{Arc, Mutex};

pub(crate) struct Setup {
    _listener: Server,
    pub session: Arc<Mutex<Session>>,
    pub url: String,
}

const PAGE: &[u8] = include_bytes!("../../../../../modules/wifi_settings/phone/setup.html");
const SCRIPT: &[u8] = include_bytes!("../../../../../modules/wifi_settings/phone/setup.js");
const STYLE: &[u8] = include_bytes!("../../../../../modules/wifi_settings/phone/setup.css");

impl Setup {
    pub fn start(network: &Station, identity: Identity) -> Result<Self> {
        let subnet = network.lan(&network.ssid).ok_or("No setup address")?;
        let host = format!("{}:{PORT}", network.host());
        let url = format!("https://{host}");
        let session = Arc::new(Mutex::new(Session::open(now())));
        let offers = session.clone();
        let nonce = Secret::new(random::ticket::<24>());
        let listener = Server::start(PORT, Interface::AccessPoint, identity, move |req| {
            req.set(c"Cache-Control", c"no-store");
            req.set(c"X-Content-Type-Options", c"nosniff");
            req.set(c"X-Frame-Options", c"DENY");
            req.set(c"Referrer-Policy", c"no-referrer");
            req.set(
                c"Content-Security-Policy",
                c"default-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
            );
            if !subnet.allows(req.peer) || !req.same_origin(&host) {
                return req.json(
                    403,
                    &json!({"error":"Use the setup network and address on the puck."}),
                );
            }
            match respond(req, &offers, &nonce) {
                Ok(sent) => sent,
                Err(e) => req.json(e.status, &json!({"error":e.message})),
            }
        })?;
        Ok(Self {
            session,
            _listener: listener,
            url,
        })
    }
}

fn respond(req: &mut Request<'_>, offers: &Mutex<Session>, nonce: &str) -> Answer<bool> {
    if offers.lock().unwrap().view(now()) == View::Closed {
        return Err(Problem::conflict("Setup ended."));
    }
    if !req.post {
        match req.path {
            "/" => {
                req.value(
                    c"Set-Cookie",
                    format!(
                        "puck_setup={nonce}; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age=300"
                    ),
                );
                return Ok(req.send(200, c"text/html; charset=utf-8", PAGE));
            }
            "/setup.css" => return Ok(req.send(200, c"text/css", STYLE)),
            "/setup.js" => return Ok(req.send(200, c"text/javascript", SCRIPT)),
            _ => {}
        }
    }
    if req.path != "/api/wifi" {
        return Err(Problem::new("Only Wi-Fi setup is available.", 404));
    }
    if req.cookie(c"puck_setup").as_str() != nonce || req.header(c"X-Puck") != "1" {
        return Err(Problem::new("Open the address on the puck again.", 403));
    }
    let request = req.header(c"X-Puck-Request");
    if req.post {
        if req.header(c"Content-Type").split(';').next() != Some("application/json")
            || req.len > wifi::MAX
        {
            return Err("Use the Wi-Fi setup form.".into());
        }
        let data = req.body(wifi::MAX).ok_or("Incomplete Wi-Fi form.")?;
        let candidate = Settings::phone(&data)?;
        let code = offers
            .lock()
            .unwrap()
            .offer(
                now(),
                &request,
                candidate,
                u32::from_ne_bytes(random::bytes()),
            )
            .map_err(Problem::conflict)?;
        return Ok(req.json(200, &json!({"code":format!("{code:06}")})));
    }
    let code = offers
        .lock()
        .unwrap()
        .status(now(), &request)
        .map_err(Problem::conflict)?
        .map(|n| format!("{n:06}"));
    Ok(req.json(200, &json!({"code":code})))
}
