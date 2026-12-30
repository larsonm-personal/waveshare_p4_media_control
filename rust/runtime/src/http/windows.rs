use super::*;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{Foundation::GetLastError, Networking::WinHttp::*};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn failure() -> Error {
    // SAFETY: Called on the thread which made the failed WinHTTP call.
    match unsafe { GetLastError() } {
        ERROR_WINHTTP_TIMEOUT => Error::Timeout,
        ERROR_WINHTTP_SECURE_FAILURE => Error::Certificate,
        _ => Error::Offline,
    }
}
struct Handle(*mut c_void);
impl Handle {
    fn new(value: *mut c_void) -> Result<Self> {
        if value.is_null() {
            Err(failure())
        } else {
            Ok(Self(value))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
#[derive(Default)]
pub(super) struct Session {
    connection: Option<Handle>,
    session: Option<Handle>,
}
impl Session {
    pub fn connected(&self) -> bool {
        self.connection.is_some()
    }
    pub fn request(&mut self, s: &Server, r: Request<'_>, sent: impl FnOnce()) -> Result<Response> {
        let started = Instant::now();
        let ha = r.token.is_some();
        // SAFETY: WinHTTP is synchronous here. Request, connection and
        // session handles are destroyed in that order by their owners.
        unsafe {
            if self.connection.is_none() {
                let name = wide(if ha { "MediaPuck/0.1" } else { "Denon/1.0" });
                let session = Handle::new(WinHttpOpen(
                    name.as_ptr(),
                    WINHTTP_ACCESS_TYPE_NO_PROXY,
                    null(),
                    null(),
                    0,
                ))?;
                let (a, b) = if ha { (2500, 3500) } else { (1500, 2000) };
                if WinHttpSetTimeouts(session.0, a, a, a, b) == 0 {
                    return Err(failure());
                }
                self.connection = Some(Handle::new(WinHttpConnect(
                    session.0,
                    wide(&s.host).as_ptr(),
                    s.port,
                    0,
                ))?);
                self.session = Some(session);
            }
            let post = !r.body.is_empty();
            let method = wide(if post { "POST" } else { "GET" });
            let flags = if s.tls { WINHTTP_FLAG_SECURE } else { 0 };
            let req = Handle::new(WinHttpOpenRequest(
                self.connection.as_ref().unwrap().0,
                method.as_ptr(),
                wide(r.path).as_ptr(),
                null(),
                null(),
                null(),
                flags,
            ))?;
            let disabled = WINHTTP_DISABLE_REDIRECTS
                | WINHTTP_DISABLE_COOKIES
                | WINHTTP_DISABLE_AUTHENTICATION;
            if WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&raw const disabled).cast(),
                4,
            ) == 0
            {
                return Err(failure());
            }
            let headers = zeroize::Zeroizing::new(match r.token {
                Some(t) => format!(
                    "Authorization: Bearer {t}\r\n{}",
                    if post {
                        "Content-Type: application/json\r\n"
                    } else {
                        ""
                    }
                ),
                None => "Content-Type: text/xml; charset=\"utf-8\"\r\n".into(),
            });
            let h = zeroize::Zeroizing::new(wide(&headers));
            let n = u32::try_from(r.body.len()).map_err(|_| Error::Large)?;
            let body = if post { r.body.as_ptr().cast() } else { null() };
            if WinHttpSendRequest(req.0, h.as_ptr(), (h.len() - 1) as u32, body, n, n, 0) == 0 {
                return Err(failure());
            }
            sent();
            if WinHttpReceiveResponse(req.0, null_mut()) == 0 {
                return Err(failure());
            }
            let mut reply = Response::default();
            let mut size = 4u32;
            if WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut reply.status).cast(),
                &mut size,
                null_mut(),
            ) == 0
            {
                return Err(failure());
            }
            if reply.status != 200 || (post && ha) {
                return Ok(reply);
            }
            let mut block = [0u8; 4096];
            let started = if ha { Instant::now() } else { started };
            loop {
                let mut count = 0;
                if WinHttpReadData(
                    req.0,
                    block.as_mut_ptr().cast(),
                    block.len() as u32,
                    &mut count,
                ) == 0
                {
                    return Err(failure());
                }
                if started.elapsed().as_millis() > if ha { 4000 } else { 5000 } {
                    return Err(Error::Timeout);
                }
                if count == 0 {
                    break;
                }
                if reply.body.len() + count as usize > r.limit {
                    return Err(Error::Large);
                }
                reply.body.extend_from_slice(&block[..count as usize]);
            }
            Ok(reply)
        }
    }
}
