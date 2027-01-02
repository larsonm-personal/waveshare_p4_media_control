//! Home Assistant REST observations and explicit, single-attempt service calls.
#![forbid(unsafe_code)]
pub use home_observer::{Failure, MAX_AGE_MS, MAX_ATTEMPTS, Outcome, Schedule};
use json_values::{Json, JsonExt, json};
use media_transport::http::{self, Client, Request, Response, Server};
mod discovery;
mod reading;
pub use discovery::*;
pub use reading::{Entity, Media, Reading, RequestError, RequestIssue, State, decode};
#[cfg(test)]
mod tests;

pub use home_observer::ids::{accessory, remote, scene, switch, valid_id};

/// Only a confirmed binary state is usable by a switch controller.
/// Keep the transport's retry decision when a read fails.
pub fn switch_state(reply: &Reading) -> Result<bool, Outcome> {
    let state = reply.as_ref().map_err(|e| e.outcome())?;
    match state.state.as_str() {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(Outcome::Retry),
    }
}

/// Parse only the authority. The caller checks local network membership
/// before accepting the optional cleartext scheme.
pub fn server(origin: &str, allow_http: bool) -> Option<Server> {
    if origin.len() > 264 {
        return None;
    }
    let (scheme, authority) = origin.split_once("://")?;
    let tls = match scheme {
        "https" => true,
        "http" if allow_http => false,
        _ => return None,
    };
    let (host, port) = match authority.split_once(':') {
        Some((host, p))
            if !p.is_empty() && p.len() <= 5 && p.bytes().all(|c| c.is_ascii_digit()) =>
        {
            (host, p.parse::<u16>().ok()?)
        }
        Some(_) => return None,
        None => (authority, if tls { 443 } else { 80 }),
    };
    if host.is_empty()
        || port == 0
        || host.starts_with(['.', '-'])
        || host.ends_with('-')
        || host.contains("..")
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'))
    {
        return None;
    }
    Some(Server::new(host, port, tls))
}

/// A service acknowledgement never supplies a state sample. Keep the
/// failure cause until the caller has applied any account-wide cooldown.
pub type ServiceResult = Result<(), RequestError>;

pub fn service_outcome(reply: ServiceResult) -> Outcome {
    reply.map_or_else(RequestError::outcome, |()| Outcome::Ok)
}

fn service_result(response: http::Result<Response>) -> ServiceResult {
    checked_response(response).map(|_| ())
}

fn checked_response(response: http::Result<Response>) -> Result<Response, RequestError> {
    let reply = response.map_err(RequestError::Transport)?;
    match reply.status {
        200 => Ok(reply),
        status => Err(RequestError::Response(Failure::Http(status))),
    }
}

pub struct Session(Client);
impl Session {
    pub fn new(server: Server) -> Self {
        Self(Client::new(server))
    }
    pub fn reset(&mut self) {
        self.0.reset();
    }

    pub fn read(&mut self, token: &str, id: &str) -> Reading {
        if !accessory(id) && !valid_id(id, "media_player.") {
            return Err(RequestError::Entity("Invalid entity"));
        }
        let limit = if cfg!(target_os = "espidf") {
            32 * 1024
        } else {
            256 * 1024
        };
        let response = self
            .0
            .request(
                Request {
                    path: &format!("/api/states/{id}"),
                    token: Some(token),
                    body: "",
                    limit,
                },
                || {},
            )
            .map_err(RequestError::Transport)?;
        decode(id, response.status, response.body)
    }

    /// Acknowledgement only. Issue a separate read before trusting the state.
    pub fn write(
        &mut self,
        token: &str,
        id: &str,
        on: bool,
        allowed: &dyn Fn() -> bool,
        sent: impl FnOnce(),
    ) -> ServiceResult {
        let domain = if switch(id) {
            "switch"
        } else if valid_id(id, "light.") {
            "light"
        } else if on && scene(id) {
            "scene"
        } else {
            return Err(RequestError::Entity("Invalid service target"));
        };
        let action = if on { "turn_on" } else { "turn_off" };
        let body = json!({ "entity_id": id }).to_string();
        service_result(self.0.request_if(
            Request {
                path: &format!("/api/services/{domain}/{action}"),
                token: Some(token),
                body: &body,
                limit: 32 * 1024,
            },
            allowed,
            sent,
        ))
    }
    pub fn ir(
        &mut self,
        token: &str,
        id: &str,
        group: &str,
        key: &str,
        allowed: &dyn Fn() -> bool,
    ) -> ServiceResult {
        if !remote(id) || !(1..=64).contains(&group.len()) || !(1..=64).contains(&key.len()) {
            return Err(RequestError::Entity("Invalid IR command"));
        }
        let method = if id.starts_with("remote.") {
            "remote"
        } else {
            "puck_ir"
        };
        let path = format!("/api/services/{method}/send_command");
        let body = json!({ "entity_id": id, "device": group, "command": key }).to_string();
        let response = self.0.request_if(
            Request {
                path: &path,
                token: Some(token),
                body: &body,
                limit: 32768,
            },
            allowed,
            || {},
        );
        match response {
            Ok(r) if !matches!(r.status, 200 | 401 | 403 | 429) => {
                Err(RequestError::Entity("IR command refused"))
            }
            reply => service_result(reply),
        }
    }
    pub fn commands(&mut self, token: &str, id: &str) -> Result<Vec<u8>, RequestError> {
        if !valid_id(id, "infrared.") {
            return Err(RequestError::Entity("Invalid emitter"));
        }
        let body = json!({ "entity_id": id }).to_string();
        let response = self.0.request(
            Request {
                path: "/api/services/puck_ir/list_commands?return_response",
                token: Some(token),
                body: &body,
                limit: 32768,
            },
            || {},
        );
        Ok(checked_response(response)?.body)
    }
}

#[cfg(windows)]
fn desktop_token() -> Result<zeroize::Zeroizing<String>, RequestError> {
    let token = zeroize::Zeroizing::new(std::env::var("PUCK_HA_TOKEN").unwrap_or_default());
    if !http::valid_token(&token) {
        return Err(RequestError::Session("Check PUCK_HA_TOKEN"));
    }
    Ok(token)
}

#[cfg(windows)]
pub fn desktop_read(server: &Server, id: &str) -> Reading {
    let token = desktop_token()?;
    Session::new(server.clone()).read(&token, id)
}

#[cfg(windows)]
pub fn desktop_write(server: &Server, id: &str, on: bool, sent: impl FnOnce()) -> Outcome {
    let Ok(token) = desktop_token() else {
        return Outcome::StopSession;
    };
    if !accessory(id) {
        return Outcome::StopEntity;
    }
    service_outcome(Session::new(server.clone()).write(&token, id, on, &|| true, sent))
}
