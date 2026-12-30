//! NVS handles and device-bound authenticated storage. The SDK supplies
//! protected key storage, the random source and PSA key operations.
use super::sdk::*;
use crate::{
    prelude::*,
    private::{Kind, Record, Secret, Store},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    ffi::{CString, c_char},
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
    fn esp_fill_random(bytes: *mut u8, n: usize);
}

pub fn random(data: &mut [u8]) {
    unsafe {
        esp_fill_random(data.as_mut_ptr(), data.len());
    }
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
        unsafe {
            nvs_close(self.0);
        }
    }
}
impl Handle {
    fn open(name: &str, write: bool) -> Result<Option<Self>> {
        let name = CString::new(name).map_err(|_| "Invalid namespace")?;
        let mut h = 0;
        let error = unsafe { nvs_open(name.as_ptr(), i32::from(write), &mut h) };
        if error == MISSING && !write {
            return Ok(None);
        }
        status(error)?;
        Ok(Some(Self(h)))
    }
}

pub struct Nvs;
impl Nvs {
    fn key(space: &str, create: bool) -> Result<Secret<Vec<u8>>> {
        if !unsafe { media_storage_protected() } {
            return Err("Protected NVS required".into());
        }
        static LOCK: Mutex<()> = Mutex::new(());
        let _lock = LOCK.lock().unwrap();
        let entry = c"aes_v1";
        let store = Handle::open(space, create)?.ok_or("Missing device key")?;
        let mut key = Zeroizing::new(vec![0; 32]);
        let mut len = key.len();
        let code = unsafe { nvs_get_blob(store.0, entry.as_ptr(), key.as_mut_ptr(), &mut len) };
        if code == MISSING && create {
            random(&mut key);
            unsafe {
                status(nvs_set_blob(
                    store.0,
                    entry.as_ptr(),
                    key.as_ptr(),
                    key.len(),
                ))?;
                status(nvs_commit(store.0))?;
            }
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
        let h = store.0;
        let k = name.as_ptr();
        // SAFETY: The handle owns this namespace for the call, all keys and
        // text are NUL terminated, and blob lengths come from the slices.
        unsafe {
            let result = match value {
                Some(data) if data.len() > key.limit => return Err("Record too large".into()),
                Some(data) => match key.kind {
                    Kind::Blob => nvs_set_blob(h, k, data.as_ptr(), data.len()),
                    Kind::Text => nvs_set_str(
                        h,
                        k,
                        CString::new(data)
                            .map_err(|_| "Invalid stored text")?
                            .as_ptr(),
                    ),
                    Kind::Number if data.len() == 8 => {
                        nvs_set_u64(h, k, u64::from_le_bytes(data.try_into().unwrap()))
                    }
                    Kind::Byte if data.len() == 1 => nvs_set_u8(h, k, data[0]),
                    _ => return Err("Invalid stored number".into()),
                },
                None => nvs_erase_key(h, k),
            };
            if !allow_missing || result != MISSING {
                status(result)?;
            }
            status(nvs_commit(h))
        }
    }
}
impl Nvs {
    fn fetch(&self, key: Record, lost: Option<&mut bool>) -> Result<Option<Vec<u8>>> {
        let Some(store) = Handle::open(key.namespace, false)? else {
            return Ok(None);
        };
        let name = CString::new(key.name).map_err(|_| "Invalid key")?;
        let h = store.0;
        let k = name.as_ptr();
        // SAFETY: Query the length first, bound the allocation by the record
        // type, and check for a changed length after the second call.
        unsafe {
            if matches!(key.kind, Kind::Number) {
                let mut value = 0;
                let rc = nvs_get_u64(h, k, &mut value);
                if rc == MISSING {
                    return Ok(None);
                }
                status(rc)?;
                return Ok(Some(value.to_le_bytes().to_vec()));
            }
            if matches!(key.kind, Kind::Byte) {
                let mut v = 0;
                let code = nvs_get_u8(h, k, &mut v);
                if code == MISSING {
                    return Ok(None);
                }
                status(code)?;
                return Ok(Some(vec![v]));
            }
            let text = matches!(key.kind, Kind::Text);
            let get = |p: *mut u8, len: &mut usize| {
                if text {
                    nvs_get_str(h, k, p.cast(), len)
                } else {
                    nvs_get_blob(h, k, p, len)
                }
            };
            let mut len = 0;
            let code = get(null_mut(), &mut len);
            if code == MISSING {
                return Ok(None);
            }
            status(code)?;
            if len == 0 || len > key.limit + usize::from(text) {
                return Err("Invalid stored length".into());
            }
            let mut buf = vec![0; len];
            let code = get(buf.as_mut_ptr(), &mut len);
            if code == MISSING
                && !text
                && let Some(lost) = lost
            {
                // ESP-IDF can drop a bad chunk while checking its CRC. Let
                // it remove the dangling index and verify disappearance.
                let mut n = buf.len();
                get(buf.as_mut_ptr(), &mut n);
                *lost = get(null_mut(), &mut n) == MISSING;
            }
            status(code)?;
            if len != buf.len() || text && buf.pop() != Some(0) {
                return Err("Incomplete record".into());
            }
            Ok(Some(buf))
        }
    }
}
impl crate::device::wheel::Storage for Nvs {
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
        random(iv);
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
