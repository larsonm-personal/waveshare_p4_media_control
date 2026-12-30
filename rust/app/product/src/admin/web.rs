//! Dashboard sessions belong to the HTTPS task. The room receives only
//! authenticated commands and explicit session termination notifications.
use super::{
    Answer, Credentials, LoginLimit, Problem, Station, Subnet, same,
    sdk::{self, Request, Server},
};
use crate::{
    prelude::*,
    private::{Secret, Store, devices::Devices, take_field},
};
use puck_policy::dial::browser::REQUEST_LIMIT;
use std::ffi::CStr;

pub const PORT: u16 = 18443;
const SESSION_MS: u64 = 15 * 60 * 1000;
const MAX_INPUT: usize = 48 * 1024;
struct Asset {
    path: &'static str,
    mime: &'static CStr,
    body: &'static [u8],
}
include!(concat!(env!("OUT_DIR"), "/dashboard.rs"));

struct Session {
    id: Secret<String>,
    expires: u64,
    scope: String,
}
pub enum Payload {
    Data(Json),
    Dial(crate::display::DialBody),
}
impl Payload {
    fn send(self, req: &mut Request) -> bool {
        match self {
            Self::Data(data) => req.json(200, &data),
            Self::Dial(body) => req.send(200, c"application/json", &body.bytes),
        }
    }
}

type Dispatch = Box<dyn FnMut(&str, &str, Json, bool) -> Answer<Payload> + Send>;
struct Dashboard {
    auth: Credentials,
    host: String,
    subnet: Subnet,
    limit: LoginLimit,
    sessions: Vec<Session>,
    dispatch: Dispatch,
}
pub fn start(
    store: &impl Store,
    devices: &mut Devices,
    station: &Station,
    dispatch: impl FnMut(&str, &str, Json, bool) -> Answer<Payload> + Send + 'static,
) -> Result<Server> {
    let (auth, identity) = devices.webmin(store)?;
    let subnet = station.lan(&auth.ssid);
    if subnet.prefix == 0 {
        return Err("Network not approved".into());
    }
    let host = format!("{}:{PORT}", station.host());
    let mut dashboard = Dashboard {
        auth,
        host,
        subnet,
        limit: LoginLimit::default(),
        sessions: Vec::new(),
        dispatch: Box::new(dispatch),
    };
    Server::start(PORT, false, identity, move |req| {
        match dashboard.serve(req) {
            Ok(sent) => sent,
            Err(problem) => req.json(problem.status, &obj!("error"=>problem.message)),
        }
    })
}

fn receive(req: &mut Request, control: bool) -> Answer {
    let limit = if control { REQUEST_LIMIT } else { MAX_INPUT };
    if !(1..=limit).contains(&req.len)
        || !req.header(c"Content-Type").starts_with("application/json")
    {
        return Err("Expected a JSON object.".into());
    }
    let mut bytes = req.body(limit).ok_or("Incomplete request.")?;
    // The room validates raw control syntax. Parsing a tree here would
    // discard duplicate fields before the bounded decoder can reject them.
    if control {
        return Ok(Json::String(
            String::from_utf8(mem::take(&mut *bytes)).map_err(|_| "Invalid request.")?,
        ));
    }
    Ok(Json::parse(&*bytes)
        .filter(Json::is_object)
        .ok_or("Invalid request.")?)
}

impl Dashboard {
    fn serve(&mut self, req: &mut Request) -> Answer<bool> {
        req.set(c"X-Content-Type-Options", c"nosniff");
        req.set(c"X-Frame-Options", c"DENY");
        req.set(c"Cross-Origin-Resource-Policy", c"same-origin");
        if !self.subnet.allows(req.peer) || !req.same_origin(&self.host) {
            return Err(Problem::new("Use the Webmin address on this Wi-Fi.", 403));
        }
        let path = req.path.split('?').next().unwrap_or_default();
        if !req.post && !path.starts_with("/api/") {
            let file = ASSETS
                .iter()
                .find(|f| f.path == path)
                .ok_or_else(|| Problem::new("No such file.", 404))?;
            req.set(c"Content-Encoding", c"gzip");
            req.set(c"Content-Security-Policy",c"default-src 'self'; img-src 'self' data:; frame-ancestors 'none'; object-src 'none'; base-uri 'none'; form-action 'none'");
            req.set(
                c"Cache-Control",
                if path == "/" {
                    c"no-store"
                } else {
                    c"private, max-age=86400"
                },
            );
            return Ok(req.send(200, file.mime, file.body));
        }
        req.set(c"Cache-Control", c"no-store");
        let action = path
            .strip_prefix("/api/")
            .filter(|_| req.header(c"X-Puck") == "1")
            .ok_or_else(|| Problem::new("Open Webmin first.", 403))?;
        let build = req.header(c"X-Puck-Build");
        if !build.is_empty() && build != VERSION {
            return Ok(req.json(409, &obj!("reload"=>true)));
        }
        self.api(req, action)
    }
    fn verify(&mut self, doc: &mut Json, t: u64) -> Answer<()> {
        let password = take_field(doc, "password");
        let wait = self.limit.retry_after(t);
        if wait != 0 {
            return Err(Problem::new(
                format!("Please wait {wait} s before trying again."),
                429,
            ));
        }
        let ok = password.is_some_and(|p| self.auth.verify(&p));
        self.limit.record(t, ok);
        if !ok {
            return Err(Problem::new(
                "Sign-in failed. Check your password and try again.",
                401,
            ));
        }
        Ok(())
    }
    fn logout(&mut self, index: usize) {
        let old = self.sessions.remove(index);
        let _ = (self.dispatch)(&old.id, "logout", Json::Null, true);
    }
    fn api(&mut self, req: &mut Request, action: &str) -> Answer<bool> {
        let post = req.post;
        let mut data = if post {
            receive(req, action == "input")?
        } else {
            Json::object()
        };
        let t = now();
        let cookie = req.cookie(c"puck_session");
        for i in (0..self.sessions.len()).rev() {
            if self.sessions[i].expires <= t {
                self.logout(i);
            }
        }
        let index = self.sessions.iter().position(|s| same(&s.id, &cookie));
        if !post && action == "ready" {
            return Ok(req.json(200, &obj!("build"=>VERSION)));
        }
        if post && action == "login" {
            self.verify(&mut data, t)?;
            if let Some(i) = index {
                self.logout(i);
            } else if self.sessions.len() >= 6 {
                self.logout(0);
            }
            let id = Secret::new(sdk::ticket::<24>());
            req.value(
                c"Set-Cookie",
                format!(
                    "puck_session={}; Path=/; HttpOnly; Secure; SameSite=Strict",
                    *id
                ),
            );
            let scope = format!(
                "{}-{}",
                u32::from_ne_bytes(sdk::random()),
                u32::from_ne_bytes(sdk::random())
            );
            self.sessions.push(Session {
                id,
                expires: t + SESSION_MS,
                scope,
            });
            return Ok(req.json(200, &Json::object()));
        }
        let i = index.ok_or_else(|| Problem::new("Sign in to Webmin.", 401))?;
        if post && action == "logout" {
            self.logout(i);
            req.set(
                c"Set-Cookie",
                c"puck_session=; Max-Age=0; Path=/; HttpOnly; Secure; SameSite=Strict",
            );
            return Ok(req.json(200, &Json::object()));
        }
        self.sessions[i].expires = t + SESSION_MS;
        if post
            && action == "allow-pairing"
            && data["allow"]
                .as_bool()
                .ok_or("Expected a pairing choice.")?
        {
            self.verify(&mut data, t)?;
        }
        if !post && matches!(action, "dial" | "state") {
            let prefix = format!("\"{}-", self.sessions[i].scope);
            let tag = req.header(c"If-None-Match");
            let serial = if action == "dial" {
                tag.strip_prefix(&prefix)
                    .and_then(|v| v.strip_suffix('"'))
                    .unwrap_or_default()
            } else {
                ""
            };
            let result = (self.dispatch)(&cookie, action, serial.into(), false)?;
            #[cfg(feature = "timing")]
            if action == "state" && req.header(c"X-Puck-Timing") == "drain" {
                crate::device::timing::next_art(&req.header(c"X-Puck-Artwork"));
                crate::device::timing::drain();
            }
            let current = match &result {
                Payload::Data(Json::Null) => {
                    req.value(c"ETag", tag);
                    return Ok(req.send(304, c"text/plain", b""));
                }
                Payload::Dial(body) => body.serial,
                Payload::Data(_) => return Err("No current dial".into()),
            };
            req.value(
                if action == "dial" {
                    c"ETag"
                } else {
                    c"X-Puck-Dial-Tag"
                },
                format!("{prefix}{current}\""),
            );
            return Ok(result.send(req));
        }
        let _preview =
            (post && action == "buttons" && data["action"] == "preview").then(sdk::Preview::begin);
        let response = (self.dispatch)(&cookie, action, data, post)?;
        Ok(response.send(req))
    }
}
