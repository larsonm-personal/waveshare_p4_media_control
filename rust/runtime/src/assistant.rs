//! Home Assistant REST observations and explicit, single-attempt service calls.
use crate::{
    http::{self, Client, Request, Response, Server},
    value::{Json, JsonExt},
};
use home_observer::Failure;
pub use home_observer::{MAX_AGE_MS, MAX_ATTEMPTS, Outcome, Schedule};
mod discovery;
mod reading;
pub use discovery::*;
pub use reading::{Entity, Media, ReadError, Reading, State, decode};
#[cfg(test)]
mod tests;

pub fn valid_id(id: &str, prefix: &str) -> bool {
    id.len() <= 128
        && id.strip_prefix(prefix).is_some_and(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        })
}
pub fn switch(id: &str) -> bool {
    valid_id(id, "switch.")
}
pub fn accessory(id: &str) -> bool {
    switch(id) || valid_id(id, "light.")
}
pub fn scene(id: &str) -> bool {
    valid_id(id, "scene.")
}
pub fn remote(id: &str) -> bool {
    valid_id(id, "remote.") || valid_id(id, "infrared.")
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

fn service_result(response: http::Result<Response>) -> Outcome {
    match response {
        Ok(r) if r.status == 200 => Outcome::Ok,
        Ok(r) => Failure::Http(r.status).outcome(),
        Err(error) => ReadError::Transport(error).outcome(),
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
            return Err(ReadError::Entity("Invalid entity"));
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
            .map_err(ReadError::Transport)?;
        decode(id, response.status, response.body)
    }

    /// Acknowledgement only. Issue a separate read before trusting the state.
    pub fn write(&mut self, token: &str, id: &str, on: bool, sent: impl FnOnce()) -> Outcome {
        let domain = if switch(id) {
            "switch"
        } else if valid_id(id, "light.") {
            "light"
        } else if on && scene(id) {
            "scene"
        } else {
            return Outcome::StopEntity;
        };
        let action = if on { "turn_on" } else { "turn_off" };
        let body = obj! {"entity_id"=>id}.to_string();
        service_result(self.0.request(
            Request {
                path: &format!("/api/services/{domain}/{action}"),
                token: Some(token),
                body: &body,
                limit: 32 * 1024,
            },
            sent,
        ))
    }
    pub fn ir(&mut self, token: &str, id: &str, group: &str, key: &str) -> Outcome {
        if !remote(id) || !(1..=64).contains(&group.len()) || !(1..=64).contains(&key.len()) {
            return Outcome::StopEntity;
        }
        let method = if id.starts_with("remote.") {
            "remote"
        } else {
            "puck_ir"
        };
        let path = format!("/api/services/{method}/send_command");
        let body = obj! {"entity_id"=>id,"device"=>group,"command"=>key}.to_string();
        match self.0.request(
            Request {
                path: &path,
                token: Some(token),
                body: &body,
                limit: 32768,
            },
            || {},
        ) {
            Ok(r) if r.status == 200 => Outcome::Ok,
            Ok(_) => Outcome::StopEntity,
            Err(_) => Outcome::Retry,
        }
    }
    pub fn commands(&mut self, token: &str, id: &str) -> http::Result<Response> {
        if !valid_id(id, "infrared.") {
            return Err(http::Error::Invalid);
        }
        let body = obj! {"entity_id"=>id}.to_string();
        self.0.request(
            Request {
                path: "/api/services/puck_ir/list_commands?return_response",
                token: Some(token),
                body: &body,
                limit: 32768,
            },
            || {},
        )
    }
}

#[cfg(windows)]
fn desktop_token() -> Result<zeroize::Zeroizing<String>, ReadError> {
    let token = zeroize::Zeroizing::new(std::env::var("PUCK_HA_TOKEN").unwrap_or_default());
    if !http::valid_token(&token) {
        return Err(ReadError::Session("Check PUCK_HA_TOKEN"));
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
    Session::new(server.clone()).write(&token, id, on, sent)
}
