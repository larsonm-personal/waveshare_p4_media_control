//! ESP-IDF owns the TLS task and serializes requests. Borrow the request
//! and its socket address only during that task's synchronous callback.
use crate::{prelude::*, private::Secret};
use media_clients::lan::Identity;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr,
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
        loopback: bool,
    ) -> Handle;
    fn media_preview_begin() -> u32;
    fn vTaskPrioritySet(task: Handle, priority: u32);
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
    fn esp_fill_random(dst: *mut u8, len: usize);
}
pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    unsafe {
        esp_fill_random(bytes.as_mut_ptr(), N);
    }
    bytes
}
pub fn ticket<const N: usize>() -> String {
    use std::fmt::Write;
    let mut value = String::with_capacity(2 * N);
    for b in random::<N>() {
        write!(&mut value, "{b:02x}").unwrap();
    }
    value
}

pub struct Preview(u32);
impl Preview {
    pub fn begin() -> Self {
        Self(unsafe { media_preview_begin() })
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        unsafe {
            vTaskPrioritySet(ptr::null_mut(), self.0);
        }
    }
}

pub struct Request<'a> {
    raw: Handle,
    pub path: &'a str,
    pub post: bool,
    pub len: usize,
    pub peer: &'a [u8],
    headers: Vec<CString>,
    failed: bool,
}

impl Request<'_> {
    pub fn header(&self, name: &CStr) -> String {
        #[cfg(feature = "ota")]
        let mut data = [0; 1088];
        #[cfg(not(feature = "ota"))]
        let mut data = [0; 128];
        let rc = unsafe {
            httpd_req_get_hdr_value_str(self.raw, name.as_ptr(), data.as_mut_ptr(), data.len())
        };
        if rc != 0 {
            return String::new();
        }
        CStr::from_bytes_until_nul(&data)
            .ok()
            .and_then(|s| s.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    }
    pub fn same_origin(&self, host: &str) -> bool {
        let origin = self.header(c"Origin");
        self.header(c"Host") == host
            && ((!self.post && origin.is_empty()) || origin.strip_prefix("https://") == Some(host))
    }
    pub fn cookie(&self, name: &CStr) -> Secret<String> {
        let mut data = Secret::new([0; 64]);
        let mut n = data.len();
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
        let n = unsafe { httpd_req_recv(self.raw, bytes.as_mut_ptr(), bytes.len()) };
        (n > 0).then_some(n as usize)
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
        self.failed |= unsafe { httpd_resp_set_hdr(self.raw, name.as_ptr(), value.as_ptr()) } != 0;
    }
    pub fn value(&mut self, name: &'static CStr, value: impl Into<Vec<u8>>) {
        let Ok(s) = CString::new(value) else {
            self.failed = true;
            return;
        };
        self.failed |= unsafe { httpd_resp_set_hdr(self.raw, name.as_ptr(), s.as_ptr()) } != 0;
        self.headers.push(s);
    }
    pub fn send(&mut self, code: u16, mime: &CStr, body: &[u8]) -> bool {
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
        !self.failed
            && unsafe {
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
    certificate: String,
    key: Secret<String>,
}
pub struct Server {
    handle: Handle,
    context: *mut Context,
}
impl Server {
    pub fn start(
        port: u16,
        loopback: bool,
        tls: Identity,
        handler: impl FnMut(&mut Request<'_>) -> bool + Send + 'static,
    ) -> Result<Self> {
        let mut cert = tls.certificate;
        let mut key = Secret::new(tls.key);
        if cert.is_empty() || key.is_empty() {
            return Err("Missing identity".into());
        }
        cert.push('\0');
        key.push('\0');
        let stored = Box::new(Context {
            handler: Box::new(handler),
            certificate: cert,
            key,
        });
        let cert = stored.certificate.as_ptr();
        let cert_len = stored.certificate.len();
        let key = stored.key.as_ptr();
        let key_len = stored.key.len();
        let context = Box::into_raw(stored);
        // The SDK may call the handler before start returns.
        let handle = unsafe {
            media_web_start(context.cast(), cert, cert_len, key, key_len, port, loopback)
        };
        if handle.is_null() {
            unsafe {
                drop(Box::from_raw(context));
            }
            return Err("Cannot start HTTPS".into());
        }
        Ok(Self { handle, context })
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        // Stop joins the server task. On error the SDK may still hold ctx.
        if unsafe { httpd_ssl_stop(self.handle) } == 0 {
            unsafe {
                drop(Box::from_raw(self.context));
            }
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
    let Ok(path) = unsafe { CStr::from_ptr(uri) }.to_str() else {
        return -1;
    };
    let peer = unsafe { std::slice::from_raw_parts(ip, size) };
    let handler = unsafe { &mut (*ctx.cast::<Context>()).handler };
    let mut req = Request {
        raw,
        path,
        post,
        len,
        peer,
        headers: Vec::new(),
        failed: false,
    };
    if handler(&mut req) { 0 } else { -1 }
}
