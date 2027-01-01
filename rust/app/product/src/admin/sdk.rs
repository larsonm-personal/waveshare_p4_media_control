//! ESP-IDF owns the TLS task and serializes requests. Borrow the request
//! and its socket address only during that task's synchronous callback.
use crate::prelude::*;
use player_clients::{Identity, Pem};
use puck_controller::view::Payload;
use puck_profiles::Secret;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr::NonNull,
};
type Handle = *mut c_void;
unsafe extern "C" {
    fn media_web_start(
        ctx: Handle,
        cert: *const u8,
        cert_len: usize,
        key: *const u8,
        key_len: usize,
        port: u16,
        interface: *const c_char,
    ) -> Handle;
    fn httpd_ssl_stop(server: Handle) -> i32;
    fn httpd_req_get_hdr_value_str(
        req: Handle,
        name: *const c_char,
        out: *mut u8,
        size: usize,
    ) -> i32;
    fn httpd_req_get_cookie_val(
        req: Handle,
        name: *const c_char,
        out: *mut u8,
        size: *mut usize,
    ) -> i32;
    fn httpd_req_recv(req: Handle, bytes: *mut u8, n: usize) -> i32;
    fn httpd_resp_set_type(req: Handle, mime: *const c_char) -> i32;
    fn httpd_resp_set_hdr(req: Handle, field: *const c_char, value: *const c_char) -> i32;
    fn httpd_resp_set_status(req: Handle, status: *const c_char) -> i32;
    fn httpd_resp_send(req: Handle, body: *const u8, n: isize) -> i32;
}

pub struct Request<'a> {
    raw: Handle,
    pub path: &'a str,
    pub post: bool,
    pub len: usize,
    pub peer: &'a [u8],
    headers: Vec<CString>,
    headers_failed: bool,
    read_failed: bool,
}

const HEADER_CAPACITY: usize = if cfg!(feature = "ota") { 1088 } else { 128 };

impl Request<'_> {
    pub fn respond(&mut self, payload: Payload) -> bool {
        match payload {
            Payload::Unchanged => self.send(304, c"text/plain", b""),
            Payload::Data(data) => self.json(200, &data),
            Payload::Pages(body) => {
                let _sending = crate::device::timing::Span::new("pageSend");
                self.send(200, c"application/json", body.as_bytes())
            }
            Payload::Dial(body) => self.send(200, c"application/json", &body.bytes),
        }
    }
    pub fn header(&self, name: &CStr) -> String {
        let mut data = [0; HEADER_CAPACITY];
        self.header_into(name, &mut data).to_owned()
    }
    pub fn header_into<'a>(&self, name: &CStr, data: &'a mut [u8]) -> &'a str {
        // SAFETY: the callback borrows a live request. The key is terminated and
        // IDF receives the exact destination capacity.
        let rc = unsafe {
            httpd_req_get_hdr_value_str(self.raw, name.as_ptr(), data.as_mut_ptr(), data.len())
        };
        if rc != 0 {
            return "";
        }
        CStr::from_bytes_until_nul(data)
            .ok()
            .and_then(|s| s.to_str().ok())
            .unwrap_or_default()
    }
    pub fn same_origin(&self, host: &str) -> bool {
        let mut data = [0; HEADER_CAPACITY];
        if self.header_into(c"Host", &mut data) != host {
            return false;
        }
        let origin = self.header_into(c"Origin", &mut data);
        (!self.post && origin.is_empty()) || origin.strip_prefix("https://") == Some(host)
    }
    pub fn cookie(&self, name: &CStr) -> Secret<String> {
        let mut data = Secret::new([0; 64]);
        let mut n = data.len();
        // SAFETY: IDF receives a live request, a terminated key, and the
        // full capacity of the writable buffer through its size parameter.
        let rc =
            unsafe { httpd_req_get_cookie_val(self.raw, name.as_ptr(), data.as_mut_ptr(), &mut n) };
        let mut out = Secret::new(String::new());
        if rc == 0
            && let Ok(v) = CStr::from_bytes_until_nul(&data[..])
        {
            out.push_str(v.to_str().unwrap_or_default());
        }
        out
    }
    pub fn read(&mut self, bytes: &mut [u8]) -> Option<usize> {
        // SAFETY: IDF borrows the request and this buffer for one read.
        let n = unsafe { httpd_req_recv(self.raw, bytes.as_mut_ptr(), bytes.len()) };
        if n > 0 && (n as usize) <= bytes.len() {
            return Some(n as usize);
        }
        self.read_failed = true;
        self.set(c"Connection", c"close");
        None
    }
    pub fn body(&mut self, limit: usize) -> Option<Secret<Vec<u8>>> {
        if !(1..=limit).contains(&self.len) {
            return None;
        }
        let mut buf = Secret::new(vec![0; self.len]);
        let mut used = 0;
        while used < self.len {
            used += self.read(&mut buf[used..])?;
        }
        Some(buf)
    }
    // IDF retains header pointers until send. Keep dynamic values alive
    // across the whole request, even if the vector is reallocated.
    pub fn set(&mut self, name: &'static CStr, value: &'static CStr) {
        // SAFETY: both strings have static storage, including through the eventual
        // send.
        self.headers_failed |=
            unsafe { httpd_resp_set_hdr(self.raw, name.as_ptr(), value.as_ptr()) } != 0;
    }
    pub fn value(&mut self, name: &'static CStr, value: impl Into<Vec<u8>>) {
        let Ok(s) = CString::new(value) else {
            self.headers_failed = true;
            return;
        };
        // SAFETY: the key is static and moving this CString into headers keeps its
        // allocation alive until the request ends.
        self.headers_failed |=
            unsafe { httpd_resp_set_hdr(self.raw, name.as_ptr(), s.as_ptr()) } != 0;
        self.headers.push(s);
    }
    pub fn send(&mut self, code: u16, mime: &'static CStr, body: &[u8]) -> bool {
        let status = match code {
            200 => c"200 OK",
            202 => c"202 Accepted",
            204 => c"204 No Content",
            304 => c"304 Not Modified",
            401 => c"401 Unauthorized",
            403 => c"403 Forbidden",
            404 => c"404 Not Found",
            409 => c"409 Conflict",
            413 => c"413 Content Too Large",
            422 => c"422 Unprocessable Content",
            429 => c"429 Too Many Requests",
            500 => c"500 Internal Server Error",
            503 => c"503 Service Unavailable",
            _ => c"400 Bad Request",
        };
        if self.headers_failed {
            return false;
        }
        // SAFETY: status and MIME strings are static and this request owns
        // any dynamic headers. IDF reads the body before returning.
        unsafe {
            httpd_resp_set_status(self.raw, status.as_ptr()) == 0
                && httpd_resp_set_type(self.raw, mime.as_ptr()) == 0
                && httpd_resp_send(self.raw, body.as_ptr(), body.len() as isize) == 0
        }
    }
    pub fn json(&mut self, code: u16, data: &Json) -> bool {
        self.send(code, c"application/json", data.to_string().as_bytes())
    }
}

type Handler = Box<dyn FnMut(&mut Request<'_>) -> bool + Send>;
struct Context {
    handler: Handler,
    pem: Pem,
}
pub enum Interface {
    Loopback,
    Station,
    AccessPoint,
}

impl Interface {
    fn key(self) -> *const c_char {
        match self {
            Self::Loopback => std::ptr::null(),
            Self::Station => c"WIFI_STA_DEF".as_ptr(),
            Self::AccessPoint => c"WIFI_AP_DEF".as_ptr(),
        }
    }
}

pub struct Server {
    handle: NonNull<c_void>,
    context: *mut Context,
}
impl Server {
    pub fn start(
        port: u16,
        interface: Interface,
        tls: Identity,
        handler: impl FnMut(&mut Request<'_>) -> bool + Send + 'static,
    ) -> Result<Self> {
        let pem = tls.pem().ok_or("Invalid identity")?;
        let stored = Box::new(Context {
            handler: Box::new(handler),
            pem,
        });
        let cert = stored.pem.certificate.as_ptr();
        let cert_len = stored.pem.certificate.len();
        let key = stored.pem.key.as_ptr();
        let key_len = stored.pem.key.len();
        let context = Box::into_raw(stored);
        // SAFETY: the SDK can invoke the handler before start returns.
        // The box keeps the callback and both PEM buffers at stable
        // addresses until server shutdown joins the task.
        let handle = unsafe {
            media_web_start(
                context.cast(),
                cert,
                cert_len,
                key,
                key_len,
                port,
                interface.key(),
            )
        };
        let Some(handle) = NonNull::new(handle) else {
            // SAFETY: a failed start leaves no registered callbacks. The
            // adapter joins a partially registered server before returning.
            unsafe { drop(Box::from_raw(context)) };
            return Err("Cannot start HTTPS".into());
        };
        Ok(Self { handle, context })
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        // SAFETY: only the owner of a successful start stops this handle.
        if unsafe { httpd_ssl_stop(self.handle.as_ptr()) } == 0 {
            // SAFETY: stop joined the server task. Reclaim its box once.
            // If stop fails, the task may still use it, so leave it alive.
            unsafe { drop(Box::from_raw(self.context)) };
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn media_web_handle(
    ctx: Handle,
    raw: Handle,
    uri: *const c_char,
    post: bool,
    len: usize,
    ip: *const u8,
    size: usize,
) -> i32 {
    if ctx.is_null() || raw.is_null() || uri.is_null() || ip.is_null() || !matches!(size, 4 | 16) {
        return -1;
    }
    // SAFETY: serve supplies the request's terminated URI for this call.
    let Ok(path) = unsafe { CStr::from_ptr(uri) }.to_str() else {
        return -1;
    };
    // SAFETY: serve supplies four or sixteen bytes in its stack-local socket
    // address and the handler cannot retain the slice.
    let peer = unsafe { std::slice::from_raw_parts(ip, size) };
    // SAFETY: IDF serializes callbacks per server and only this field of its boxed
    // context is borrowed mutably.
    let handler = unsafe { &mut (*ctx.cast::<Context>()).handler };
    let mut req = Request {
        raw,
        path,
        post,
        len,
        peer,
        headers: Vec::new(),
        headers_failed: false,
        read_failed: false,
    };
    // A handler can send an error reply after a body timeout. Returning
    // success would tell IDF to drain the missing bytes and wait a second
    // time on the only HTTPS task. Close just that connection instead.
    if handler(&mut req) && !req.read_failed {
        0
    } else {
        -1
    }
}
