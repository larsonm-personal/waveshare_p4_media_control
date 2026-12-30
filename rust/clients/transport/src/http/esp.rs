//! One owner for one synchronous ESP-IDF HTTP client. The normal equipment
//! session and the on-device test browser share this SDK boundary.
use super::{Error, Result, Server};
use std::{
    ffi::{CStr, c_char, c_void},
    ptr::{NonNull, null},
};

type Handle = *mut c_void;
unsafe extern "C" {
    fn media_http_init(url: *const c_char, assistant: bool, tls: bool, ca: *const c_char)
    -> Handle;
    fn media_http_certificate_error(client: Handle) -> bool;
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
    fn esp_http_client_perform(client: Handle) -> i32;
    fn esp_http_client_cleanup(client: Handle) -> i32;
}

/// A client lives on its owning task. Header keys, values and URLs are
/// copied by IDF. A certificate supplied at creation has static storage.
pub struct Connection(NonNull<c_void>);

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: the task owns this handle until cleanup returns.
        unsafe {
            esp_http_client_cleanup(self.0.as_ptr());
        }
    }
}

impl Connection {
    /// # Safety
    /// Transfer a newly created synchronous IDF client or a null pointer.
    /// Keep any callback state and borrowed certificates alive through Drop.
    /// No other code may operate on the handle.
    pub unsafe fn from_raw(raw: *mut c_void) -> Result<Self> {
        NonNull::new(raw).map(Self).ok_or(Error::Offline)
    }

    pub(super) fn new(server: &Server, url: &CStr, assistant: bool) -> Result<Self> {
        let trust = server.ca.map_or(null(), CStr::as_ptr);
        // SAFETY: the adapter copies the URL. The trust root is static.
        unsafe { Self::from_raw(media_http_init(url.as_ptr(), assistant, server.tls, trust)) }
    }

    pub(super) fn url(&mut self, url: &CStr) -> Result<()> {
        // SAFETY: IDF parses and copies the terminated URL on this task.
        if unsafe { esp_http_client_set_url(self.0.as_ptr(), url.as_ptr()) } != 0 {
            return Err(Error::Invalid);
        }
        Ok(())
    }

    pub fn method(&mut self, post: bool) -> Result<()> {
        // SAFETY: this client is exclusively borrowed. The adapter maps the flag
        // to an IDF method.
        if unsafe { media_http_method(self.0.as_ptr(), post) } {
            Ok(())
        } else {
            Err(Error::Offline)
        }
    }

    pub fn set(&mut self, key: &CStr, value: &CStr) -> Result<()> {
        // SAFETY: IDF copies the key and value from these terminated strings.
        if unsafe { esp_http_client_set_header(self.0.as_ptr(), key.as_ptr(), value.as_ptr()) } != 0
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }

    pub fn remove(&mut self, key: &CStr) {
        // SAFETY: IDF looks up the terminated key during this call only.
        // Removing an optional header that was never sent is harmless.
        unsafe {
            esp_http_client_delete_header(self.0.as_ptr(), key.as_ptr());
        }
    }

    pub fn open(&mut self, length: usize) -> Result<()> {
        let size = i32::try_from(length).map_err(|_| Error::Large)?;
        // SAFETY: the exclusive client owns its configuration and size fits IDF's
        // signed length.
        if unsafe { esp_http_client_open(self.0.as_ptr(), size) } != 0 {
            // SAFETY: the failed open still owns its transport error handle.
            if unsafe { media_http_certificate_error(self.0.as_ptr()) } {
                return Err(Error::Certificate);
            }
            return Err(Error::Offline);
        }
        Ok(())
    }

    pub(super) fn no_delay(&mut self) {
        // SAFETY: this connection owns the client. The adapter checks
        // for an open descriptor before changing the socket option.
        unsafe { media_http_nodelay(self.0.as_ptr()) }
    }

    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        let size = i32::try_from(data.len()).map_err(|_| Error::Large)?;
        if size == 0 {
            return Ok(());
        }
        // SAFETY: IDF reads from this exact slice before returning.
        let sent = unsafe { esp_http_client_write(self.0.as_ptr(), data.as_ptr(), size) };
        // A short write is ambiguous. Never repeat an action automatically.
        if sent != size {
            return Err(Error::Offline);
        }
        Ok(())
    }

    fn status(&self) -> Result<u16> {
        // SAFETY: the status belongs to this task's live client.
        let status = unsafe { esp_http_client_get_status_code(self.0.as_ptr()) };
        if !(100..=599).contains(&status) {
            return Err(Error::Invalid);
        }
        Ok(status as u16)
    }

    pub fn fetch(&mut self) -> Result<(u16, usize)> {
        // SAFETY: the client and its event context remain live throughout the
        // blocking fetch.
        let length = unsafe { esp_http_client_fetch_headers(self.0.as_ptr()) };
        if length < 0 {
            return Err(Error::Offline);
        }
        let size = usize::try_from(length).map_err(|_| Error::Large)?;
        Ok((self.status()?, size))
    }

    /// Complete a request whose body is captured by IDF callbacks.
    pub fn perform(&mut self) -> Result<u16> {
        // SAFETY: all callbacks finish on this task before the retained context
        // can be released.
        if unsafe { esp_http_client_perform(self.0.as_ptr()) } != 0 {
            return Err(Error::Offline);
        }
        self.status()
    }

    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let size = i32::try_from(buf.len()).map_err(|_| Error::Large)?;
        // SAFETY: no code retains the buffer after this synchronous read.
        let n = unsafe { esp_http_client_read(self.0.as_ptr(), buf.as_mut_ptr(), size) };
        if !(0..=size).contains(&n) {
            return Err(Error::Truncated);
        }
        Ok(n as usize)
    }

    pub(super) fn complete(&self) -> bool {
        // SAFETY: IDF reads this client's current response state synchronously.
        unsafe { esp_http_client_is_complete_data_received(self.0.as_ptr()) }
    }
    pub(super) fn persistent(&self) -> bool {
        // SAFETY: IDF inspects only the transport owned by this client.
        unsafe { esp_http_client_is_persistent_connection(self.0.as_ptr()) }
    }
}
