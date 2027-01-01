//! NVS handles and device-bound authenticated storage. The SDK supplies
//! protected key storage and PSA key operations.
use super::sdk::*;
use crate::prelude::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use puck_profiles::{Kind, Record, Secret, Store};
use std::{
    ffi::{CStr, CString, c_char},
    ptr::null_mut,
    sync::Mutex,
};
use zeroize::Zeroizing;

const MISSING: i32 = 0x1102;
const NONCE: usize = 12;
const TAG: usize = 16;
const PREFIX: &str = "sealed:v1:";

unsafe extern "C" {
    fn nvs_open(name: *const c_char, write: i32, out: *mut u32) -> i32;
    fn nvs_get_blob(h: u32, k: *const c_char, v: *mut u8, size: *mut usize) -> i32;
    fn nvs_get_str(h: u32, k: *const c_char, v: *mut c_char, size: *mut usize) -> i32;
    fn nvs_get_u64(h: u32, k: *const c_char, v: *mut u64) -> i32;
    fn nvs_set_u64(h: u32, k: *const c_char, v: u64) -> i32;
    fn nvs_get_u8(h: u32, k: *const c_char, v: *mut u8) -> i32;
    fn nvs_set_blob(h: u32, k: *const c_char, v: *const u8, size: usize) -> i32;
    fn nvs_set_str(h: u32, k: *const c_char, v: *const c_char) -> i32;
    fn nvs_set_u8(h: u32, k: *const c_char, v: u8) -> i32;
    fn nvs_erase_key(h: u32, k: *const c_char) -> i32;
    fn nvs_commit(h: u32) -> i32;
    fn nvs_close(h: u32);
}

fn status(code: i32) -> Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(format!("NVS error {code:#x}"))
    }
}
struct Handle(u32);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: only a successful open creates a handle. It has one owner.
        unsafe {
            nvs_close(self.0);
        }
    }
}
impl Handle {
    fn open(name: &str, write: bool) -> Result<Option<Self>> {
        let name = CString::new(name).map_err(|_| "Invalid namespace")?;
        let mut h = 0;
        // SAFETY: the namespace is terminated and the output handle is local.
        let error = unsafe { nvs_open(name.as_ptr(), i32::from(write), &mut h) };
        if error == MISSING && !write {
            return Ok(None);
        }
        status(error)?;
        Ok(Some(Self(h)))
    }

    fn commit(&self) -> Result<()> {
        // SAFETY: the namespace stays open through this synchronous commit.
        status(unsafe { nvs_commit(self.0) })
    }

    fn set(&self, name: &CStr, kind: Kind, data: &[u8]) -> Result<()> {
        let k = name.as_ptr();
        let code = match kind {
            Kind::Blob => {
                // SAFETY: NVS copies the slice and key before returning.
                unsafe { nvs_set_blob(self.0, k, data.as_ptr(), data.len()) }
            }
            Kind::Text => {
                let text = CString::new(data).map_err(|_| "Invalid stored text")?;
                // SAFETY: both strings outlive the call and are NUL terminated.
                unsafe { nvs_set_str(self.0, k, text.as_ptr()) }
            }
            Kind::Number => {
                let bytes = data.try_into().map_err(|_| "Invalid stored number")?;
                // SAFETY: the key stays live and the number is passed by value.
                unsafe { nvs_set_u64(self.0, k, u64::from_le_bytes(bytes)) }
            }
            Kind::Byte => {
                let [value] = data else {
                    return Err("Invalid stored number".into());
                };
                // SAFETY: the key stays live and the byte is passed by value.
                unsafe { nvs_set_u8(self.0, k, *value) }
            }
        };
        status(code)
    }

    /// None requests the size. On a second read NVS must be given the
    /// actual buffer length even if a concurrent write changed the record.
    fn bytes(&self, name: &CStr, text: bool, dst: Option<&mut [u8]>) -> (i32, usize) {
        let (out, mut size) = match dst {
            Some(buf) => (buf.as_mut_ptr(), buf.len()),
            None => (null_mut(), 0),
        };
        let code = if text {
            // SAFETY: NVS measures the string including the terminator on
            // a null query, and otherwise writes at most size bytes.
            unsafe { nvs_get_str(self.0, name.as_ptr(), out.cast(), &mut size) }
        } else {
            // SAFETY: same contract for the byte buffer with no terminator.
            unsafe { nvs_get_blob(self.0, name.as_ptr(), out, &mut size) }
        };
        (code, size)
    }
}

pub struct Nvs;
impl Nvs {
    pub(crate) fn protected() -> bool {
        // SAFETY: this read-only adapter checks the running storage configuration.
        unsafe { media_storage_protected() }
    }

    #[cfg(any(feature = "board", feature = "live"))]
    pub(crate) fn forget_key(space: &'static str) -> Result<()> {
        Nvs.write(Record::blob(space, "aes_v1", 32), None, true)
    }

    fn key(space: &str, create: bool) -> Result<Secret<Vec<u8>>> {
        if !Self::protected() {
            return Err("Protected NVS required".into());
        }
        static LOCK: Mutex<()> = Mutex::new(());
        let _lock = LOCK.lock().unwrap();
        let entry = c"aes_v1";
        let store = Handle::open(space, create)?.ok_or("Missing device key")?;
        let mut key = Zeroizing::new(vec![0; 32]);
        let (code, len) = store.bytes(entry, false, Some(&mut key));
        if code == MISSING && create {
            super::random::fill(&mut key);
            store.set(entry, Kind::Blob, &key)?;
            store.commit()?;
        } else {
            status(code)?;
            if len != key.len() {
                return Err("Incorrect key length".into());
            }
        }
        Ok(key)
    }
    fn transform(
        space: &str,
        context: &str,
        encrypt: bool,
        nonce: &[u8],
        input: &[u8],
        out: &mut [u8],
    ) -> Result<()> {
        let key = Self::key(space, encrypt)?;
        if nonce.len() != NONCE || input.is_empty() || out.is_empty() {
            return Err("Invalid credential length".into());
        }
        // SAFETY: Only the synchronous PSA operation borrows these buffers.
        // The key and nonce have exactly 32 and 12 bytes respectively.
        let n = unsafe {
            media_aead(
                encrypt,
                key.as_ptr(),
                nonce.as_ptr(),
                context.as_ptr(),
                context.len(),
                input.as_ptr(),
                input.len(),
                out.as_mut_ptr(),
                out.len(),
            )
        };
        if n != out.len() {
            return Err("Cannot verify credential".into());
        }
        Ok(())
    }
    pub fn write(&self, key: Record, value: Option<&[u8]>, allow_missing: bool) -> Result<()> {
        let store = Handle::open(key.namespace, true)?.ok_or("Missing namespace")?;
        let name = CString::new(key.name).map_err(|_| "Invalid key")?;
        match value {
            Some(data) if data.len() > key.limit => return Err("Record too large".into()),
            Some(data) => store.set(&name, key.kind, data)?,
            None => {
                // SAFETY: name is a live C string in this open namespace.
                let code = unsafe { nvs_erase_key(store.0, name.as_ptr()) };
                if !allow_missing || code != MISSING {
                    status(code)?;
                }
            }
        }
        store.commit()
    }

    fn fetch(&self, key: Record, lost: Option<&mut bool>) -> Result<Option<Vec<u8>>> {
        let Some(store) = Handle::open(key.namespace, false)? else {
            return Ok(None);
        };
        let name = CString::new(key.name).map_err(|_| "Invalid key")?;
        let text = match key.kind {
            Kind::Number => {
                let mut value = 0;
                // SAFETY: the open handle, name and output live through the call.
                let code = unsafe { nvs_get_u64(store.0, name.as_ptr(), &mut value) };
                if code == MISSING {
                    return Ok(None);
                }
                status(code)?;
                return Ok(Some(value.to_le_bytes().to_vec()));
            }
            Kind::Byte => {
                let mut value = 0;
                // SAFETY: the output is an exclusive, one-byte destination.
                let code = unsafe { nvs_get_u8(store.0, name.as_ptr(), &mut value) };
                if code == MISSING {
                    return Ok(None);
                }
                status(code)?;
                return Ok(Some(vec![value]));
            }
            Kind::Text => true,
            Kind::Blob => false,
        };
        let (code, size) = store.bytes(&name, text, None);
        if code == MISSING {
            return Ok(None);
        }
        status(code)?;
        if size == 0 || size > key.limit.saturating_add(usize::from(text)) {
            return Err("Invalid stored length".into());
        }
        let mut buf = vec![0; size];
        let (code, received) = store.bytes(&name, text, Some(&mut buf));
        if code == MISSING
            && !text
            && let Some(lost) = lost
        {
            // ESP-IDF can drop a bad chunk while checking its CRC. Let
            // it remove the dangling index and verify disappearance.
            store.bytes(&name, false, Some(&mut buf));
            *lost = store.bytes(&name, false, None).0 == MISSING;
        }
        status(code)?;
        if received != size || text && buf.pop() != Some(0) {
            return Err("Incomplete record".into());
        }
        Ok(Some(buf))
    }
}
impl puck_storage::wheel::Storage for Nvs {
    fn report(&self, event: puck_storage::wheel::Event) {
        use puck_storage::wheel::Event;
        match event {
            Event::Active(bank) => println!("Remote pack active {}", bank.number()),
            Event::Verified(bank, bytes) => {
                println!("Remote pack verified {} {} bytes", bank.number(), bytes)
            }
            Event::Invalid => println!("OTA wheel invalid"),
            Event::Restored => println!("OTA wheel restored"),
            Event::Recovered => println!("OTA wheel recovered previous approval"),
            Event::ResetRequested => println!("OTA defaults requested"),
            Event::Cleared => println!("OTA wheel cleared"),
            Event::ResetComplete => println!("OTA defaults restored"),
            Event::ResetFailed => println!("OTA defaults incomplete"),
            Event::WifiReviewed { encrypted } => println!(
                "OTA WiFi review {}",
                if encrypted { "sealed" } else { "plain" }
            ),
            Event::WifiSaved => println!("OTA WiFi saved sealed:v1"),
            Event::HandsetsIncomplete => println!("USB handset files incomplete"),
            Event::DriveReady => println!("OTA drive wifi_password_entry.json ready"),
        }
    }

    fn read_record(&self, key: Record, lost: &mut bool) -> Result<Option<Vec<u8>>> {
        self.fetch(key, Some(lost))
    }
    fn update_record(&self, key: Record, value: Option<&[u8]>) -> Result<()> {
        self.write(key, value, true)
    }
}
impl Store for Nvs {
    fn read(&self, key: Record) -> Result<Option<Vec<u8>>> {
        self.fetch(key, None)
    }
    fn replace(&self, key: Record, value: Option<&[u8]>) -> Result<()> {
        self.write(key, value, false)
    }
    fn seal(&self, space: &str, context: &str, secret: &str) -> Result<String> {
        let mut packet = vec![0; NONCE + secret.len() + TAG];
        let (iv, body) = packet.split_at_mut(NONCE);
        super::random::fill(iv);
        Self::transform(space, context, true, iv, secret.as_bytes(), body)?;
        Ok(PREFIX.to_owned() + &STANDARD.encode(packet))
    }
    fn open(
        &self,
        space: &str,
        context: &str,
        record: &str,
        limit: usize,
    ) -> Result<Secret<String>> {
        let encoded = record.strip_prefix(PREFIX).ok_or("Invalid credential")?;
        if encoded.len() > (NONCE + limit + TAG).div_ceil(3) * 4 {
            return Err("Credential too large".into());
        }
        let packet = STANDARD.decode(encoded).map_err(|_| "Invalid credential")?;
        if packet.len() <= NONCE + TAG || packet.len() > NONCE + TAG + limit {
            return Err("Invalid credential length".into());
        }
        let (iv, body) = packet.split_at(NONCE);
        let mut secret = Zeroizing::new(vec![0; body.len() - TAG]);
        Self::transform(space, context, false, iv, body, &mut secret)?;
        Ok(Zeroizing::new(
            std::str::from_utf8(&secret)
                .map_err(|_| "Invalid credential")?
                .to_owned(),
        ))
    }
}
