//! The single NVS record for device pairings, credentials and panel history.
//! Public configuration exports must never include this data.
#[cfg(feature = "hid")]
pub mod input;
#[cfg(feature = "hid")]
pub mod output;

use super::{Record, Secret, Store};
use crate::{Credentials, Endpoint, Pairing, Subscription, prelude::*};
use player_clients::{Identity, android};
pub(super) const DEVICES: Record = Record::blob("room", "devices", 16 * 1024);
pub(super) const SECRETS: &str = "room_secrets";

fn context(name: &str, host: &str, pin: &str) -> String {
    format!("{name}/{host}/{pin}")
}

pub(crate) fn open_key(
    store: &impl Store,
    name: &str,
    host: &str,
    pin: &str,
    key: &str,
) -> Result<Secret<String>> {
    store.open(SECRETS, &context(name, host, pin), key, 4096)
}

pub(crate) fn secret(store: &impl Store, name: &str, record: &Json) -> Result<Secret<String>> {
    open_key(
        store,
        name,
        record["host"].text(),
        record["pin"].text(),
        record["key"].text(),
    )
}

/// Wizard preferences are separate from the pairings. Unchecking a
/// device only omits its setup step. It never removes an existing link.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Equipment {
    pub denon: bool,
    pub tv: bool,
    pub shield: bool,
    pub home_assistant: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Guide {
    pub selected: Equipment,
    pub finished: bool,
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
    pub fn subscription(&self, target: Endpoint, local: impl FnOnce(&str) -> bool) -> Subscription {
        Subscription::saved(target, &self.data[target.key()], local).unwrap_or_default()
    }
    pub fn address(&self, peer: Endpoint) -> &str {
        self.data[peer.key()]["host"].text()
    }
    pub fn receiver(&self) -> Option<(&str, &str)> {
        let saved = &self.data[Endpoint::Denon.key()];
        self.paired(Endpoint::Denon)
            .then(|| (saved["host"].text(), saved["model"].text()))
    }
    pub fn paired(&self, peer: Endpoint) -> bool {
        self.has(peer.key())
    }
    pub fn has_login(&self) -> bool {
        self.has("webmin")
    }
    pub fn network(&self) -> &str {
        self.data["webmin"]["wifi_ssid"].text()
    }
    pub fn guide(&self) -> Option<Guide> {
        serde_json::from_value(self.data.get("guide")?.clone()).ok()
    }
    pub fn save_guide(&mut self, store: &impl Store, progress: Guide) -> Result<()> {
        if self.guide() == Some(progress) {
            return Ok(());
        }
        self.replace(store, "guide", json!(progress))
    }
    pub fn views(&self) -> Json {
        self.get("views")
    }
    pub(crate) fn get(&self, name: &str) -> Json {
        self.data.get(name).cloned().unwrap_or_else(Json::object)
    }
    fn has(&self, name: &str) -> bool {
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
    fn replace(&mut self, store: &impl Store, name: &str, record: Json) -> Result<()> {
        let mut next = self.data.clone();
        next.set(name, record);
        self.commit(store, next)
    }
    pub fn save_views(&mut self, store: &impl Store, record: Json) -> Result<()> {
        self.replace(store, "views", record)
    }
    fn save_with_key(
        &mut self,
        store: &impl Store,
        name: &str,
        mut record: Json,
        key: &str,
    ) -> Result<()> {
        if key.is_empty() {
            return Err("Missing device key".into());
        }
        let wrapped = store.seal(
            SECRETS,
            &context(name, record["host"].text(), record["pin"].text()),
            key,
        )?;
        record.set("key", wrapped);
        self.replace(store, name, record)
    }
    pub fn receiver_changed(&self, pairing: &Pairing) -> bool {
        let Pairing::Denon { host, model } = pairing else {
            return false;
        };
        let saved = &self.data["denon"];
        self.has("denon") && (saved["host"] != host.as_str() || saved["model"] != model.as_str())
    }
    pub fn save_peer(&mut self, store: &impl Store, pairing: Pairing) -> Result<()> {
        let name = pairing.endpoint().key();
        match pairing {
            Pairing::Denon { host, model } => {
                self.replace(store, name, json!({ "host": host, "model": model }))
            }
            Pairing::Tv { host, pin, key } => {
                let record = json!({ "host": host, "model": "webOS", "pin": pin });
                self.save_with_key(store, name, record, &key)
            }
            Pairing::Shield(connection) => {
                let android::Connection { peer, identity } = connection;
                let record = json!({
                    "host": peer.host,
                    "pin": peer.fingerprint,
                    "certificate": identity.certificate
                });
                self.save_with_key(store, name, record, &identity.key)
            }
        }
    }
    pub fn forget(&mut self, store: &impl Store, peer: Endpoint) -> Result<()> {
        let mut next = self.data.clone();
        next.as_object_mut().unwrap().remove(peer.key());
        self.commit(store, next)
    }
    pub fn allow_network(&mut self, store: &impl Store, ssid: &str) -> Result<()> {
        if !self.has_login() || !(1..=32).contains(&ssid.len()) {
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
        let password = Credentials::generate(random);
        self.save_with_key(store, "webmin", json!({ "wifi_ssid": ssid }), &password)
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
        Ok((auth, self.identity(store)?))
    }

    /// The local setup network needs the same identity before there is
    /// a household SSID or a Webmin login.
    pub fn identity(&mut self, store: &impl Store) -> Result<Identity> {
        let tls = if self.has("tls") {
            let saved = &self.data["tls"];
            let key = secret(store, "tls", saved)?;
            let certificate = saved["certificate"].string();
            if certificate.is_empty() || key.is_empty() {
                return Err("Invalid TLS identity".into());
            }
            Identity { certificate, key }
        } else {
            let identity =
                Identity::generate("Media Puck", false).ok_or("Cannot generate TLS identity")?;
            self.save_with_key(
                store,
                "tls",
                json!({ "certificate": identity.certificate }),
                &identity.key,
            )?;
            identity
        };
        Ok(tls)
    }
}
