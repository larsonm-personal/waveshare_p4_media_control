//! Reuse a connection for reads against one server. The owner discards
//! the session after an error and never replays a request.
use super::{Error, Request, Response, Result, Server, esp::Connection, read_body};
use std::ffi::{CStr, CString};
use zeroize::Zeroizing;

#[derive(Default)]
pub(super) struct Session(Option<Connection>);

impl Session {
    pub fn connected(&self) -> bool {
        self.0.is_some()
    }

    pub fn request(
        &mut self,
        server: &Server,
        form_agent: Option<&'static CStr>,
        request: Request<'_>,
        allowed: &dyn Fn() -> bool,
        sent: impl FnOnce(),
    ) -> Result<Response> {
        let assistant = request.token.is_some();
        let url = CString::new(server.origin() + request.path).map_err(|_| Error::Invalid)?;
        let client = match &mut self.0 {
            Some(client) => {
                client.url(&url)?;
                client
            }
            slot @ None => slot.insert(Connection::new(server, &url, assistant)?),
        };
        let post = !request.body.is_empty();
        client.method(post)?;
        if let Some(agent) = form_agent {
            client.set(c"User-Agent", agent)?;
        }
        if let Some(token) = request.token {
            let auth = Zeroizing::new(format!("Bearer {token}\0"));
            let value = CStr::from_bytes_with_nul(auth.as_bytes()).map_err(|_| Error::Invalid)?;
            client.set(c"Authorization", value)?;
        }
        if post {
            let ty = if form_agent.is_some() {
                c"application/x-www-form-urlencoded"
            } else if assistant {
                c"application/json"
            } else {
                c"text/xml; charset=utf-8"
            };
            client.set(c"Content-Type", ty)?;
        }
        client.open(request.body.len())?;
        if post {
            client.no_delay();
            if !allowed() {
                return Err(Error::Cancelled);
            }
            client.write(request.body.as_bytes())?;
        }
        sent();
        let (status, length) = client.fetch()?;
        if assistant {
            client.remove(c"Authorization");
        }
        if post {
            client.remove(c"Content-Type");
        }
        if status != 200 {
            return Ok(Response {
                status: status.into(),
                body: Vec::new(),
            });
        }
        // An HTTP/1.0 stream can end at a clean FIN. A length-delimited
        // body still needs IDF's completion check after the final read.
        let body = read_body::<1024>(length, request.limit, |buf| client.read(buf))?;
        if !client.complete() {
            return Err(Error::Truncated);
        }
        if !client.persistent() {
            self.0 = None;
        }
        Ok(Response {
            status: status.into(),
            body,
        })
    }
}
