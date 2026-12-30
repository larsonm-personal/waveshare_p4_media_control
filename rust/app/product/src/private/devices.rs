//! The single NVS record for device pairings, credentials and panel history.
//! Public configuration exports must never include this data.
use super::{Record, Secret, Store, take_field};
use crate::{admin::Credentials, prelude::*};
use media_clients::lan::Identity;
const DEVICES: Record = Record::blob("room", "devices", 16 * 1024);
const SECRETS: &str = "room_secrets";

fn context(name: &str, record: &Json) -> String {
    format!("{name}/{}/{}", record["host"].text(), record["pin"].text())
}

pub fn secret(store: &impl Store, name: &str, record: &Json) -> Result<Secret<String>> {
    store.open(SECRETS, &context(name, record), record["key"].text(), 4096)
}

pub struct Devices {
    data: Json,
}
impl Devices {
    pub fn open(store: &impl Store) -> Result<Self> {
        let data = match store.read(DEVICES)? {
            None => Json::object(),
            Some(bytes) => serde_json::from_slice::<Json>(&bytes)
                .ok()
                .filter(|v| v.is_object() && bytes.len() <= DEVICES.limit)
                .ok_or("Invalid device records")?,
        };
        Ok(Self { data })
    }
    pub fn get(&self, name: &str) -> Json {
        self.data.get(name).cloned().unwrap_or_else(Json::object)
    }
    pub fn has(&self, name: &str) -> bool {
        self.data[name]
            .as_object()
            .is_some_and(|record| !record.is_empty())
    }
    fn commit(&mut self, store: &impl Store, next: Json) -> Result<()> {
        let bytes = serde_json::to_vec(&next).map_err(|_| "Invalid device records")?;
        if bytes.len() > DEVICES.limit {
            return Err("Device records too large".into());
        }
        store.replace(DEVICES, Some(&bytes))?;
        self.data = next;
        Ok(())
    }
    pub fn save(&mut self, store: &impl Store, name: &str, mut record: Json) -> Result<()> {
        if record.contains("key") {
            let plain = take_field(&mut record, "key").ok_or("Invalid device key")?;
            let wrapped = store.seal(SECRETS, &context(name, &record), &plain)?;
            record.set("key", wrapped);
        }
        let mut next = self.data.clone();
        next.set(name, record);
        self.commit(store, next)
    }
    pub fn forget(&mut self, store: &impl Store, name: &str) -> Result<()> {
        let mut next = self.data.clone();
        next.as_object_mut().unwrap().remove(name);
        self.commit(store, next)
    }
    pub fn allow_network(&mut self, store: &impl Store, ssid: &str) -> Result<()> {
        if !self.has("webmin") || !(1..=32).contains(&ssid.len()) {
            return Err("No login or network".into());
        }
        let mut next = self.data.clone();
        next["webmin"].set("wifi_ssid", ssid);
        self.commit(store, next)
    }
    pub fn generate_login(
        &mut self,
        store: &impl Store,
        ssid: &str,
        random: &[u8; 20],
    ) -> Result<()> {
        if !(1..=32).contains(&ssid.len()) {
            return Err("No network".into());
        }
        let mut password = Credentials::generate(random);
        self.save(
            store,
            "webmin",
            obj!("wifi_ssid"=>ssid,"key"=>mem::take(&mut *password)),
        )
    }
    pub fn password(&self, store: &impl Store) -> Result<Secret<String>> {
        secret(store, "webmin", &self.data["webmin"])
    }
    pub fn webmin(&mut self, store: &impl Store) -> Result<(Credentials, Identity)> {
        let auth = Credentials::new(
            self.data["webmin"]["wifi_ssid"].text(),
            &self.password(store)?,
        )
        .ok_or("Invalid login")?;
        let tls = if self.has("tls") {
            let saved = &self.data["tls"];
            let mut key = secret(store, "tls", saved)?;
            let certificate = saved["certificate"].string();
            if certificate.is_empty() || key.is_empty() {
                return Err("Invalid TLS identity".into());
            }
            Identity {
                certificate,
                key: mem::take(&mut key),
            }
        } else {
            let identity =
                Identity::generate("Media Puck", false).ok_or("Cannot generate TLS identity")?;
            self.save(
                store,
                "tls",
                obj!("certificate"=>identity.certificate.clone(),"key"=>identity.key.clone()),
            )?;
            identity
        };
        Ok((auth, tls))
    }
}
