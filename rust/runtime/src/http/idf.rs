use super::*;
use std::ffi::{CString, c_char, c_void};
use std::ptr::null;
use zeroize::Zeroizing;

type Handle = *mut c_void;
unsafe extern "C" {
    fn media_http_init(url: *const c_char, assistant: bool, tls: bool, ca: *const c_char)
    -> Handle;
    fn media_http_method(client: Handle, post: bool) -> bool;
    fn media_http_nodelay(client: Handle);
    fn esp_http_client_set_url(client: Handle, url: *const c_char) -> i32;
    fn esp_http_client_set_header(client: Handle, key: *const c_char, value: *const c_char) -> i32;
    fn esp_http_client_delete_header(client: Handle, key: *const c_char) -> i32;
    fn esp_http_client_open(client: Handle, len: i32) -> i32;
    fn esp_http_client_write(client: Handle, body: *const u8, len: i32) -> i32;
    fn esp_http_client_fetch_headers(client: Handle) -> i64;
    fn esp_http_client_get_status_code(client: Handle) -> i32;
    fn esp_http_client_read(client: Handle, data: *mut u8, len: i32) -> i32;
    fn esp_http_client_is_complete_data_received(client: Handle) -> bool;
    fn esp_http_client_is_persistent_connection(client: Handle) -> bool;
    fn esp_http_client_cleanup(client: Handle) -> i32;
}

#[derive(Default)]
pub(super) struct Session(Handle);
impl Drop for Session {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                esp_http_client_cleanup(self.0);
            }
        }
    }
}

impl Session {
    pub fn connected(&self) -> bool {
        !self.0.is_null()
    }
    pub fn request(&mut self, s: &Server, r: Request<'_>, sent: impl FnOnce()) -> Result<Response> {
        let ha = r.token.is_some();
        let url = CString::new(s.origin() + r.path).map_err(|_| Error::Invalid)?;
        let n = i32::try_from(r.body.len()).map_err(|_| Error::Large)?;
        // SAFETY: Only this worker uses the handle. The client copies URLs
        // and headers. An injected trust root has static storage.
        unsafe {
            if self.0.is_null() {
                self.0 =
                    media_http_init(url.as_ptr(), ha, s.tls, s.ca.map_or(null(), |v| v.as_ptr()));
                if self.0.is_null() {
                    return Err(Error::Offline);
                }
            } else if esp_http_client_set_url(self.0, url.as_ptr()) != 0 {
                return Err(Error::Invalid);
            }
            let h = self.0;
            if !media_http_method(h, n != 0) {
                return Err(Error::Offline);
            }
            if let Some(t) = r.token {
                let token = Zeroizing::new(format!("Bearer {t}\0"));
                if esp_http_client_set_header(h, c"Authorization".as_ptr(), token.as_ptr().cast())
                    != 0
                {
                    return Err(Error::Invalid);
                }
            }
            if n != 0 {
                let ty = if ha {
                    c"application/json"
                } else {
                    c"text/xml; charset=utf-8"
                };
                if esp_http_client_set_header(h, c"Content-Type".as_ptr(), ty.as_ptr()) != 0 {
                    return Err(Error::Invalid);
                }
            }
            if esp_http_client_open(h, n) != 0 {
                return Err(Error::Offline);
            }
            if n != 0 {
                media_http_nodelay(h);
                if esp_http_client_write(h, r.body.as_ptr(), n) != n {
                    return Err(Error::Offline);
                }
            }
            sent();
            // Stream reads support HTTP/1.0 responses ended by a clean FIN
            // and still reject an early close on length-delimited bodies.
            let length = esp_http_client_fetch_headers(h);
            if length < 0 {
                return Err(Error::Offline);
            }
            let status = esp_http_client_get_status_code(h) as u32;
            if ha {
                esp_http_client_delete_header(h, c"Authorization".as_ptr());
            }
            if n != 0 {
                esp_http_client_delete_header(h, c"Content-Type".as_ptr());
            }
            let mut response = Response {
                status,
                ..Default::default()
            };
            if status != 200 {
                return Ok(response);
            }
            if length as u64 > r.limit as u64 {
                return Err(Error::Large);
            }
            response.body.reserve(length as usize);
            let mut chunk = [0; 1024];
            loop {
                let count = esp_http_client_read(h, chunk.as_mut_ptr(), chunk.len() as i32);
                if count < 0 {
                    return Err(Error::Truncated);
                }
                if count == 0 {
                    break;
                }
                if response.body.len() + count as usize > r.limit {
                    return Err(Error::Large);
                }
                response.body.extend_from_slice(&chunk[..count as usize]);
            }
            if !esp_http_client_is_complete_data_received(h) {
                return Err(Error::Truncated);
            }
            if !esp_http_client_is_persistent_connection(h) {
                *self = Self::default();
            }
            Ok(response)
        }
    }
}
