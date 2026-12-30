//! Test browser transport. Keep the connection open for live polling,
//! including unchanged frames. No credentials enter the UART log.
use super::{
    super::{
        host::{Card, Selection},
        sdk::*,
    },
    *,
};
use crate::trial::sdk::Handle;
use flate2::read::GzDecoder;
use std::ffi::{CString, c_char};
use std::io::Read;
#[derive(Default)]
struct Headers {
    tag: String,
    input: String,
    gzip: bool,
    frame: Option<Vec<u8>>,
    overflow: bool,
}
pub(crate) unsafe fn body(ctx: Handle, data: *const u8, len: usize) {
    if ctx.is_null() || data.is_null() {
        return;
    }
    // IDF lends each chunk only for this callback. Only the live browser
    // uses callbacks for the body. Other requests read their own streams.
    let h = unsafe { &mut *ctx.cast::<Headers>() };
    if let Some(frame) = &mut h.frame {
        if len > 131072 - frame.len() {
            h.overflow = true;
            return;
        }
        frame.extend_from_slice(unsafe { std::slice::from_raw_parts(data, len) });
    }
}
pub(crate) unsafe fn header(ctx: Handle, key: *const c_char, value: *const c_char) {
    // SAFETY: IDF calls on this task while the client owns the boxed headers.
    if ctx.is_null() || key.is_null() || value.is_null() {
        return;
    }
    let h = unsafe { &mut *ctx.cast::<Headers>() };
    let name = unsafe { CStr::from_ptr(key) }.to_bytes();
    let body = unsafe { CStr::from_ptr(value) }
        .to_str()
        .unwrap_or_default();
    if name.eq_ignore_ascii_case(b"ETag") {
        h.tag = body.to_owned();
    }
    if name.eq_ignore_ascii_case(b"X-Puck-Input") {
        h.input = body.to_owned();
    }
    if name.eq_ignore_ascii_case(b"Content-Encoding") {
        h.gzip = body.eq_ignore_ascii_case("gzip");
    }
    if name.eq_ignore_ascii_case(b"Retry-After") {
        println!("OTA HTTPS wait {body}");
    }
}

pub(super) struct Client {
    raw: Handle,
    headers: Box<Headers>,
}
impl Drop for Client {
    fn drop(&mut self) {
        unsafe {
            esp_http_client_cleanup(self.raw);
        }
    }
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
        let mut headers = Box::<Headers>::default();
        let ctx = std::ptr::from_mut(&mut *headers).cast();
        let raw = unsafe { media_sim_client(url.as_ptr(), ctx) };
        if raw.is_null() {
            return Err("No HTTPS client".into());
        }
        let client = Self { raw, headers };
        if path.ends_with(".js") {
            client.set(c"Accept-Encoding", "gzip")?;
        }
        Ok(client)
    }
    pub fn set(&self, name: &CStr, value: &str) -> Result<()> {
        if value.is_empty() {
            unsafe {
                esp_http_client_delete_header(self.raw, name.as_ptr());
            }
            return Ok(());
        }
        let value = CString::new(value).map_err(|_| "Invalid header")?;
        if unsafe { esp_http_client_set_header(self.raw, name.as_ptr(), value.as_ptr()) } != 0 {
            return Err("Invalid header".into());
        }
        Ok(())
    }
    fn write(&self, data: &[u8]) -> Result<()> {
        if !data.is_empty()
            && unsafe { esp_http_client_write(self.raw, data.as_ptr(), data.len() as i32) }
                != data.len() as i32
        {
            return Err("Disconnected".into());
        }
        Ok(())
    }
    // perform completes the IDF request state machine and retains the
    // TLS connection across frames, including responses without a body.
    pub fn live(&mut self, post: bool) -> Result<Response> {
        if post {
            self.set(c"Origin", ORIGIN)?;
        }
        *self.headers = Headers {
            frame: Some(Vec::new()),
            ..Default::default()
        };
        if !unsafe { media_http_method(self.raw, post) }
            || unsafe { esp_http_client_perform(self.raw) } != 0
        {
            return Err("Disconnected".into());
        }
        let h = mem::take(&mut *self.headers);
        let status = unsafe { esp_http_client_get_status_code(self.raw) };
        if h.overflow || status <= 0 {
            return Err("Invalid frame".into());
        }
        let text = String::from_utf8(h.frame.unwrap_or_default()).map_err(|_| "Bad frame")?;
        Ok(Response {
            status: status as u16,
            text: Secret::new(text),
            tag: h.tag,
            version: h.input,
        })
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
        *self.headers = Headers::default();
        if !unsafe { media_http_method(self.raw, post) }
            || unsafe { esp_http_client_open(self.raw, size as i32) } != 0
        {
            return Err("Disconnected".into());
        }
        match body {
            Body::Get => {}
            Body::Bytes(b) => self.write(b)?,
            Body::Send(_) if refused => self.write(&[0])?,
            Body::Send(_) => {
                let mut card = Card::open(size)?;
                let mut chunk = Secret::new([0; 4096]);
                while card.sent() < size {
                    if session.cancelled() {
                        return Err("Transfer cancelled".into());
                    }
                    let n = card.next(&mut chunk)?;
                    self.write(&chunk[..n])?;
                }
            }
        }
        let length = unsafe { esp_http_client_fetch_headers(self.raw) };
        let status = unsafe { esp_http_client_get_status_code(self.raw) };
        if status == 202 && matches!(fault, "lost" | "offline") {
            println!("OTA HTTPS reply lost");
            return Err("Reply lost".into());
        }
        if !(0..=131072).contains(&length) || status <= 0 {
            return Err("No response".into());
        }
        let mut buf = vec![0; length as usize];
        if length != 0
            && unsafe { esp_http_client_read_response(self.raw, buf.as_mut_ptr(), length as i32) }
                != length as i32
        {
            return Err("Response truncated".into());
        }
        let h = mem::take(&mut *self.headers);
        let text = if h.gzip {
            let mut text = String::new();
            GzDecoder::new(&buf[..])
                .take(131072)
                .read_to_string(&mut text)
                .map_err(|_| "Bad gzip")?;
            text
        } else {
            String::from_utf8(buf).map_err(|_| "Bad text")?
        };
        Ok(Response {
            status: status as u16,
            text: Secret::new(text),
            tag: h.tag,
            version: h.input,
        })
    }
}
