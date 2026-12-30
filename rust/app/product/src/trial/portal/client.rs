//! Test browser transport. Keep the connection open for live polling,
//! including unchanged frames. No credentials enter the UART log.
use super::{
    super::{
        host::{Card, Selection},
        sdk::media_sim_client,
    },
    *,
};
use crate::admin::response::{self, Capture};
use media_transport::http::esp::Connection;
use std::{cell::RefCell, ffi::CString, rc::Rc};

#[derive(Default)]
pub(in crate::trial) struct Headers {
    tag: String,
    input: String,
    gzip: bool,
    body: Capture,
}

impl Headers {
    pub fn body(&mut self, bytes: &[u8]) {
        self.body.push(bytes);
    }

    pub fn header(&mut self, key: &CStr, value: &CStr) {
        let name = key.to_bytes();
        let value = value.to_str().unwrap_or_default();
        if name.eq_ignore_ascii_case(b"ETag") {
            value.clone_into(&mut self.tag);
        } else if name.eq_ignore_ascii_case(b"X-Puck-Input") {
            value.clone_into(&mut self.input);
        } else if name.eq_ignore_ascii_case(b"Content-Encoding") {
            self.gzip = value.eq_ignore_ascii_case("gzip");
        } else if name.eq_ignore_ascii_case(b"Retry-After") {
            println!("OTA HTTPS wait {value}");
        }
    }
}

pub(super) struct Client {
    // Drop in this order. The SDK can still use its callback context while
    // it is shutting down the connection.
    connection: Connection,
    headers: Rc<RefCell<Headers>>,
}

pub(super) struct Response {
    pub status: u16,
    pub text: Secret<String>,
    pub tag: String,
    pub version: String,
}
pub(super) enum Body<'a> {
    Get,
    Bytes(&'a [u8]),
    Send(&'a Selection),
}

impl Client {
    pub fn new(path: &str) -> Result<Self> {
        let url = CString::new(format!("{ORIGIN}{path}")).map_err(|_| "Invalid request")?;
        let headers = Rc::new(RefCell::new(Headers::default()));
        let ctx = Rc::as_ptr(&headers).cast_mut().cast();
        // SAFETY: the SDK copies the URL and runs events on this task. The
        // stable Rc allocation outlives the only owner of the IDF handle.
        let connection = unsafe { Connection::from_raw(media_sim_client(url.as_ptr(), ctx)) }
            .map_err(|_| "No HTTPS client")?;
        let mut client = Self {
            connection,
            headers,
        };
        if path.ends_with(".js") {
            client.set(c"Accept-Encoding", "gzip")?;
        }
        Ok(client)
    }

    pub fn set(&mut self, name: &CStr, value: &str) -> Result<()> {
        if value.is_empty() {
            self.connection.remove(name);
        } else {
            let bytes = Secret::new(format!("{value}\0"));
            let value =
                CStr::from_bytes_with_nul(bytes.as_bytes()).map_err(|_| "Invalid header")?;
            self.connection
                .set(name, value)
                .map_err(|_| "Invalid header")?;
        }
        Ok(())
    }

    pub fn live(&mut self, post: bool) -> Result<Response> {
        if post {
            self.set(c"Origin", ORIGIN)?;
        }
        self.headers.replace(Headers {
            body: Capture::frame(),
            ..Default::default()
        });
        self.connection.method(post).map_err(|_| "Disconnected")?;
        let status = self.connection.perform().map_err(|_| "Disconnected")?;
        let h = self.headers.take();
        Ok(Response {
            status,
            text: h.body.finish(h.gzip)?,
            tag: h.tag,
            version: h.input,
        })
    }

    fn send_file(&mut self, session: &Session, size: usize) -> Result<()> {
        let mut card = Card::open(size)?;
        let mut chunk = Secret::new([0; 4096]);
        while card.sent() < size {
            if session.cancelled() {
                return Err("Transfer cancelled".into());
            }
            let n = card.next(&mut chunk)?;
            self.connection
                .write(&chunk[..n])
                .map_err(|_| "Disconnected")?;
        }
        Ok(())
    }

    pub fn request(&mut self, session: &Session, body: Body<'_>) -> Result<Response> {
        let post = !matches!(&body, Body::Get);
        let fault = match &body {
            Body::Send(file) => file.fault.as_str(),
            _ => "",
        };
        let refused = matches!(fault, "nosession" | "nogrant" | "origin");
        let size = match &body {
            Body::Get => 0,
            Body::Bytes(data) => data.len(),
            Body::Send(_) if refused => 1,
            Body::Send(file) => file.size,
        };
        if post {
            self.set(
                c"Origin",
                if fault == "origin" {
                    "https://other.invalid"
                } else {
                    ORIGIN
                },
            )?;
        }

        self.headers.take();
        self.connection.method(post).map_err(|_| "Disconnected")?;
        self.connection.open(size).map_err(|_| "Disconnected")?;
        match body {
            Body::Get => {}
            Body::Bytes(b) => self.connection.write(b).map_err(|_| "Disconnected")?,
            Body::Send(_) if refused => self.connection.write(&[0]).map_err(|_| "Disconnected")?,
            Body::Send(_) => self.send_file(session, size)?,
        }
        let (status, length) = self.connection.fetch().map_err(|_| "No response")?;
        if status == 202 && matches!(fault, "lost" | "offline") {
            println!("OTA HTTPS reply lost");
            return Err("Reply lost".into());
        }
        if length > response::LIMIT {
            return Err("No response".into());
        }
        let mut buf = Secret::new(vec![0; length]);
        let mut remaining = &mut buf[..];
        while !remaining.is_empty() {
            let received = self
                .connection
                .read(remaining)
                .map_err(|_| "Response truncated")?;
            if received == 0 {
                return Err("Response truncated".into());
            }
            remaining = &mut remaining[received..];
        }
        let h = self.headers.take();
        Ok(Response {
            status,
            text: response::decode(buf, h.gzip)?,
            tag: h.tag,
            version: h.input,
        })
    }
}
