//! ESP-IDF adapters. Each transport, its verification context and any
//! client certificate buffers stay alive until esp_transport_destroy.
use super::*;
use core::{
    ffi::{c_char, c_void},
    fmt::Write,
    ptr::null_mut,
};
use std::ffi::CString;
type Handle = *mut c_void;
unsafe extern "C" {
    fn esp_timer_get_time() -> i64;
    fn esp_transport_tcp_init() -> Handle;
    fn esp_transport_ssl_init() -> Handle;
    fn esp_transport_ws_init(t: Handle) -> Handle;
    fn esp_transport_ws_set_path(t: Handle, path: *const c_char);
    fn esp_transport_ssl_set_client_cert_data(t: Handle, data: *const c_char, n: i32);
    fn esp_transport_ssl_set_client_key_data(t: Handle, data: *const c_char, n: i32);
    fn esp_transport_connect(t: Handle, host: *const c_char, port: i32, timeout: i32) -> i32;
    fn esp_transport_destroy(t: Handle) -> i32;
    fn esp_transport_close(t: Handle) -> i32;
    fn esp_transport_read(t: Handle, b: *mut u8, n: i32, timeout: i32) -> i32;
    fn esp_transport_write(t: Handle, b: *const u8, n: i32, timeout: i32) -> i32;
    fn esp_transport_poll_read(t: Handle, timeout: i32) -> i32;
    fn esp_transport_ws_send_raw(t: Handle, opcode: i32, b: *mut u8, n: i32, timeout: i32) -> i32;
    fn esp_transport_ws_get_read_opcode(t: Handle) -> i32;
    fn esp_transport_ws_get_read_payload_len(t: Handle) -> i32;
    fn esp_transport_ws_get_fin_flag(t: Handle) -> bool;
    fn media_attach(t: Handle, context: *mut c_void);
    fn media_nodelay(t: Handle);
    fn media_hash(bytes: *const u8, len: usize, out: *mut u8) -> bool;
    fn media_public(bytes: *const u8, len: usize, out: *mut u8, capacity: usize) -> usize;
    fn media_issue(
        name: *const c_char,
        rsa: bool,
        cert: *mut u8,
        key: *mut u8,
        capacity: usize,
    ) -> bool;
}
pub fn now() -> u64 {
    // SAFETY: ESP-IDF owns the monotonic microsecond clock.
    unsafe { esp_timer_get_time() as u64 / 1000 }
}

pub fn hash(bytes: &[u8]) -> Option<[u8; 32]> {
    let mut digest = [0; 32];
    // SAFETY: The adapter writes exactly one digest on success.
    unsafe { media_hash(bytes.as_ptr(), bytes.len(), digest.as_mut_ptr()) }.then_some(digest)
}

pub fn public(bytes: &[u8], pem: bool) -> Option<Vec<u8>> {
    let mut out = vec![0u8; 1024];
    let text;
    let data = if pem {
        text = CString::new(bytes).ok()?;
        text.as_bytes_with_nul()
    } else {
        bytes
    };
    // SAFETY: Both bounded slices remain live for this synchronous parse.
    let n = unsafe { media_public(data.as_ptr(), data.len(), out.as_mut_ptr(), out.len()) };
    if n == 0 || n > out.len() {
        return None;
    }
    out.truncate(n);
    Some(out)
}
pub fn generate(name: &str, rsa: bool) -> Option<Identity> {
    let cn = CString::new(format!("CN={name}")).ok()?;
    let mut cert = vec![0; 2048];
    let mut key = vec![0; 2048];
    // SAFETY: Both PEM destinations have the stated capacity.
    if !unsafe {
        media_issue(
            cn.as_ptr(),
            rsa,
            cert.as_mut_ptr(),
            key.as_mut_ptr(),
            key.len(),
        )
    } {
        return None;
    }
    let pem = |mut data: Vec<u8>| {
        data.truncate(data.iter().position(|&v| v == 0)?);
        String::from_utf8(data).ok()
    };
    Some(Identity {
        certificate: pem(cert)?,
        key: pem(key)?,
    })
}

#[derive(Default)]
struct Verification {
    expected: String,
    observed: String,
    certificate: Option<CString>,
    key: Option<CString>,
    leaf: Vec<u8>,
}

/// # Safety
/// Synchronous leaf callback. The SDK supplies a readable DER slice and
/// the handle originally passed by this task to media_attach.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn media_verify(ctx: *mut c_void, der: *const u8, n: usize) -> bool {
    if ctx.is_null() || der.is_null() || n == 0 || n > isize::MAX as usize {
        return false;
    }
    // SAFETY: Only the borrowing transport can invoke this callback.
    let v = unsafe { &mut *ctx.cast::<Verification>() };
    let data = unsafe { core::slice::from_raw_parts(der, n) };
    let Some(digest) = hash(data) else {
        return false;
    };
    v.observed.clear();
    for byte in digest {
        let _ = write!(v.observed, "{byte:02X}");
    }
    if !v.expected.is_empty() {
        return v.observed == v.expected;
    }
    v.leaf = data.to_vec();
    true
}

#[derive(Default)]
pub(super) struct Socket {
    stream: Handle,
    socket: Handle,
    check: Option<Box<Verification>>,
    pub peer_der: Vec<u8>,
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.close();
    }
}
impl Socket {
    pub fn close(&mut self) {
        // SAFETY: Take each unique transport handle once, WebSocket first.
        unsafe {
            if !self.socket.is_null() {
                esp_transport_close(self.socket);
                esp_transport_destroy(self.socket);
                self.socket = null_mut();
            }
            if !self.stream.is_null() {
                esp_transport_destroy(self.stream);
                self.stream = null_mut();
            }
        }
        self.check = None;
        self.peer_der.clear();
    }
    pub fn connected(&self) -> bool {
        !self.socket.is_null()
    }
    pub fn tcp(&mut self, host: &str, port: u16) -> Result<()> {
        self.close();
        let host = CString::new(host).map_err(|_| Fault::Invalid)?;
        // SAFETY: The transport borrows the host only during connect.
        unsafe {
            self.socket = esp_transport_tcp_init();
            if !self.connected()
                || esp_transport_connect(self.socket, host.as_ptr(), port.into(), 2500) < 0
            {
                self.close();
                return Err(Fault::Closed);
            }
        }
        Ok(())
    }
    pub fn connect(
        &mut self,
        peer: &mut Peer,
        port: u16,
        path: Option<&str>,
        id: Option<&Identity>,
    ) -> Result<()> {
        self.close();
        if peer.fingerprint.is_empty() && !peer.enroll {
            return Err(Fault::Rejected);
        }
        let host = CString::new(peer.host.as_str()).map_err(|_| Fault::Invalid)?;
        let path = path
            .map(CString::new)
            .transpose()
            .map_err(|_| Fault::Invalid)?;
        let mut v = Box::new(Verification {
            expected: peer.fingerprint.clone(),
            ..Default::default()
        });
        if let Some(id) = id {
            v.certificate =
                Some(CString::new(id.certificate.as_str()).map_err(|_| Fault::Invalid)?);
            v.key = Some(CString::new(id.key.as_str()).map_err(|_| Fault::Invalid)?);
        }
        // SAFETY: Box storage and certificate allocations are kept at stable
        // addresses until both synchronous transports have been destroyed.
        unsafe {
            let tls = esp_transport_ssl_init();
            if tls.is_null() {
                return Err(Fault::Unavailable);
            }
            if let (Some(cert), Some(key)) = (&v.certificate, &v.key) {
                esp_transport_ssl_set_client_cert_data(
                    tls,
                    cert.as_ptr(),
                    cert.as_bytes().len() as i32,
                );
                esp_transport_ssl_set_client_key_data(
                    tls,
                    key.as_ptr(),
                    key.as_bytes().len() as i32,
                );
            }
            self.check = Some(v);
            let check = self.check.as_deref_mut().unwrap() as *mut Verification;
            media_attach(tls, check.cast());
            let timeout = if let Some(path) = &path {
                self.stream = tls;
                self.socket = esp_transport_ws_init(tls);
                if !self.connected() {
                    self.close();
                    return Err(Fault::Unavailable);
                }
                esp_transport_ws_set_path(self.socket, path.as_ptr());
                4000
            } else {
                self.socket = tls;
                5500
            };
            if esp_transport_connect(self.socket, host.as_ptr(), port.into(), timeout) < 0
                || (&(*check).observed).is_empty()
            {
                self.close();
                return Err(Fault::Closed);
            }
            peer.fingerprint.clone_from(&(*check).observed);
            peer.enroll = false;
            self.peer_der = mem::take(&mut (*check).leaf);
            media_nodelay(tls);
        }
        Ok(())
    }
    pub fn write(&mut self, b: &[u8]) -> Result<usize> {
        if !self.connected() {
            return Err(Fault::Closed);
        }
        // SAFETY: The socket stays live and the SDK only reads this slice.
        let n = unsafe { esp_transport_write(self.socket, b.as_ptr(), b.len() as i32, 2000) };
        usize::try_from(n).map_err(|_| Fault::Closed)
    }
    fn chunk(&mut self, b: &mut [u8], wait: u32, timeout: u32) -> Result<Option<usize>> {
        if !self.connected() {
            return Err(Fault::Closed);
        }
        // SAFETY: The SDK receives an exclusive writable slice.
        let count = unsafe {
            match esp_transport_poll_read(self.socket, wait as i32) {
                0 => return Ok(None),
                n if n < 0 => -1,
                _ => {
                    esp_transport_read(self.socket, b.as_mut_ptr(), b.len() as i32, timeout as i32)
                }
            }
        };
        if count < 0 || count as usize > b.len() {
            self.close();
            return Err(Fault::Closed);
        }
        Ok(Some(count as usize))
    }
    pub fn read(&mut self, b: &mut [u8], wait: u32, timeout: u32) -> Result<usize> {
        match self.chunk(b, wait, timeout)? {
            None => Ok(0),
            Some(0) => {
                self.close();
                Err(Fault::Closed)
            }
            Some(n) => Ok(n),
        }
    }
    pub fn frame(&mut self, ping: bool, data: &mut [u8]) -> Result<()> {
        let opcode = if ping { 0x89 } else { 0x81 };
        // SAFETY: The WebSocket may mask these exclusive bytes in place.
        if self.connected()
            && unsafe {
                esp_transport_ws_send_raw(
                    self.socket,
                    opcode,
                    data.as_mut_ptr(),
                    data.len() as i32,
                    2000,
                )
            } == data.len() as i32
        {
            return Ok(());
        }
        self.close();
        Err(Fault::Closed)
    }
    pub fn receive(&mut self, b: &mut [u8], wait: u32) -> Result<Option<(usize, usize, bool)>> {
        let Some(n) = self.chunk(b, wait, 2000)? else {
            return Ok(None);
        };
        // SAFETY: A successful chunk belongs to this WebSocket.
        unsafe {
            match esp_transport_ws_get_read_opcode(self.socket) {
                0x100 | 9 | 10 => Ok(None),
                0 | 1 => Ok(Some((
                    n,
                    esp_transport_ws_get_read_payload_len(self.socket) as usize,
                    esp_transport_ws_get_fin_flag(self.socket),
                ))),
                _ => {
                    self.close();
                    Err(Fault::Closed)
                }
            }
        }
    }
}
