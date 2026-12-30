//! Client PEM storage and synchronous leaf verification. ESP-IDF borrows
//! both from the connection until the last transport has been destroyed.
use super::{Fault, Handle, Identity, Peer, Result};
use media_transport::hash;
use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_void},
    fmt::Write,
    rc::Rc,
};
use zeroize::Zeroizing;

unsafe extern "C" {
    fn esp_transport_ssl_set_client_cert_data(t: Handle, data: *const c_char, n: i32);
    fn esp_transport_ssl_set_client_key_data(t: Handle, data: *const c_char, n: i32);
    fn media_tls_connect(
        stream: Handle,
        socket: Handle,
        context: Handle,
        host: *const c_char,
        port: i32,
        timeout: i32,
    ) -> i32;
    fn media_public(bytes: *const u8, len: usize, out: *mut u8, capacity: usize) -> usize;
    fn media_issue(
        name: *const c_char,
        rsa: bool,
        cert: *mut u8,
        key: *mut u8,
        capacity: usize,
    ) -> bool;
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
    let mut key = Zeroizing::new(vec![0; 2048]);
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
    fn read_pem(data: &[u8]) -> Option<String> {
        let pem = CStr::from_bytes_until_nul(data).ok()?.to_str().ok()?;
        (!pem.is_empty()).then(|| pem.to_owned())
    }
    Some(Identity {
        certificate: read_pem(&cert)?,
        key: Zeroizing::new(read_pem(&key)?),
    })
}

struct Verified {
    fingerprint: String,
    leaf: Vec<u8>,
}

pub(super) struct Tls {
    expected: String,
    verified: RefCell<Option<Verified>>,
    credentials: Option<super::Pem>,
}

impl Tls {
    pub(super) fn new(peer: &Peer, id: Option<&Identity>) -> Result<Rc<Self>> {
        if peer.fingerprint.is_empty() && !peer.enroll {
            return Err(Fault::Rejected);
        }
        let credentials = match id {
            Some(id) => Some(id.pem().ok_or(Fault::Invalid)?),
            None => None,
        };
        Ok(Rc::new(Self {
            expected: peer.fingerprint.clone(),
            verified: RefCell::new(None),
            credentials,
        }))
    }
}

impl super::Connection {
    pub(super) fn connect_tls(
        &self,
        host: &CStr,
        port: u16,
        timeout: i32,
        peer: &mut Peer,
    ) -> Result<Vec<u8>> {
        let tls = self.tls.as_ref().ok_or(Fault::Invalid)?;
        let stream = self.stream.raw();
        let socket = self.socket();
        if let Some(pem) = &tls.credentials {
            // The IDF setters add the PEM terminator to each supplied size.
            let cert_len = i32::try_from(pem.certificate.len()).map_err(|_| Fault::Invalid)?;
            let key_len = i32::try_from(pem.key.len()).map_err(|_| Fault::Invalid)?;
            // SAFETY: this connection retains both terminated PEM buffers
            // until the WebSocket and its underlying stream are destroyed.
            unsafe {
                esp_transport_ssl_set_client_cert_data(
                    stream,
                    pem.certificate.as_ptr().cast(),
                    cert_len - 1,
                );
                esp_transport_ssl_set_client_key_data(stream, pem.key.as_ptr().cast(), key_len - 1);
            }
        }
        let ctx = Rc::as_ptr(tls).cast_mut().cast();
        // SAFETY: IDF invokes media_verify synchronously on this task. No
        // loan of the verification result spans the call.
        if unsafe { media_tls_connect(stream, socket, ctx, host.as_ptr(), port.into(), timeout) }
            < 0
        {
            return Err(Fault::Closed);
        }
        let verified = tls.verified.take().ok_or(Fault::Closed)?;
        peer.fingerprint = verified.fingerprint;
        peer.enroll = false;
        Ok(verified.leaf)
    }
}

/// # Safety
/// The TLS adapter supplies a live Tls context and a readable leaf
/// certificate for the duration of this synchronous call.
#[unsafe(no_mangle)]
unsafe extern "C" fn media_verify(ctx: *mut c_void, der: *const u8, n: usize) -> bool {
    if ctx.is_null() || der.is_null() || n == 0 || n > isize::MAX as usize {
        return false;
    }
    // SAFETY: the stream retains its Rc through the complete handshake.
    let tls = unsafe { &*ctx.cast::<Tls>() };
    // SAFETY: the adapter supplies the leaf DER for this callback only.
    let data = unsafe { std::slice::from_raw_parts(der, n) };
    let Ok(mut verified) = tls.verified.try_borrow_mut() else {
        return false;
    };
    *verified = None;
    let Some(digest) = hash(data) else {
        return false;
    };
    let mut fingerprint = String::with_capacity(64);
    for byte in digest {
        let _ = write!(fingerprint, "{byte:02X}");
    }
    let leaf = if tls.expected.is_empty() {
        data.to_vec()
    } else if tls.expected == fingerprint {
        Vec::new()
    } else {
        return false;
    };
    *verified = Some(Verified { fingerprint, leaf });
    true
}
