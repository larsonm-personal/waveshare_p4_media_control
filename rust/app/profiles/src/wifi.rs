pub mod setup;
use super::*;
use serde::Deserialize;
use std::net::Ipv4Addr;
pub const MAX: usize = 1024;
pub const FORM: &str =
    include_str!("../../../../modules/wifi_settings/wifi_password_entry.template.json");
pub const KEY: Record = Record {
    namespace: "wifi_cfg",
    name: "network_v1",
    limit: MAX,
    kind: Kind::Text,
};
pub(super) const SPACE: &str = "wifi_key";

pub struct Settings {
    pub network: String,
    /// The router supplies the clock source when this is absent.
    pub time_server: Option<Ipv4Addr>,
    pub password: Secret<String>,
    pub encrypted: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    version: f64,
    wifi: Fields,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fields {
    ssid: String,
    #[serde(default)]
    time_server: String,
    password: String,
}
impl Drop for Fields {
    fn drop(&mut self) {
        self.password.zeroize();
    }
}

fn printable(s: &str) -> bool {
    s.bytes().all(|c| c >= 32 && c != 127)
}

fn context(ssid: &str, clock: Option<Ipv4Addr>) -> String {
    match clock {
        Some(ip) => format!("{ssid}\n{ip}"),
        None => ssid.to_owned(),
    }
}

impl Settings {
    pub fn inspect(store: &impl Store, bytes: &[u8]) -> Result<Option<Self>> {
        let data = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        if data.is_empty()
            || data.len() > MAX
            || data.contains(&0)
            || data.windows(6).any(|s| s == br"\u0000")
        {
            return Err("Invalid settings file".into());
        }
        let Entry { version, wifi } =
            serde_json::from_slice(data).map_err(|e| match e.classify() {
                serde_json::error::Category::Data
                    if e.to_string().contains("ssid") || e.to_string().contains("password") =>
                {
                    "Missing Wi-Fi fields"
                }
                serde_json::error::Category::Data if e.to_string().contains("wifi") => {
                    "Check Wi-Fi settings"
                }
                _ => "Invalid settings JSON",
            })?;
        if version != 1.0 {
            return Err("Unknown settings version".into());
        }
        Self::checked(Some(store), wifi)
    }

    /// A phone supplies a literal passphrase. Never interpret a prefix as
    /// a saved credential or pass the handset input to the USB unsealer.
    pub fn phone(bytes: &[u8]) -> Result<Self> {
        if bytes.is_empty() || bytes.len() > MAX {
            return Err("Check the Wi-Fi form".into());
        }
        let form = serde_json::from_slice(bytes).map_err(|_| "Check the Wi-Fi fields")?;
        Self::checked(None, form)?.ok_or("Enter the network name and password".into())
    }

    fn checked(store: Option<&dyn Store>, mut wifi: Fields) -> Result<Option<Self>> {
        let network = mem::take(&mut wifi.ssid);
        if network.is_empty() && wifi.password.is_empty() && wifi.time_server.is_empty() {
            return Ok(None);
        }
        if network.is_empty() || network.len() > 32 || !printable(&network) {
            return Err("Invalid network name".into());
        }
        let time_server = if wifi.time_server.is_empty() {
            None
        } else {
            let ip = wifi
                .time_server
                .parse::<Ipv4Addr>()
                .ok()
                .filter(|ip| !matches!(ip.octets()[0], 0 | 127 | 224..=255))
                .ok_or("Check time server IPv4 address")?;
            Some(ip)
        };
        let encrypted = store.is_some() && wifi.password.starts_with("sealed:");
        let password = if let Some(store) = store.filter(|_| encrypted) {
            store
                .open(SPACE, &context(&network, time_server), &wifi.password, 63)
                .map_err(|_| "Cannot unlock password")?
        } else if store.is_none() {
            Secret::new(mem::take(&mut wifi.password))
        } else {
            Secret::new(
                wifi.password
                    .strip_prefix("plain:")
                    .unwrap_or(&wifi.password)
                    .to_owned(),
            )
        };
        if !(8..=63).contains(&password.len()) || !printable(&password) {
            return Err(if encrypted {
                "Cannot unlock password"
            } else {
                "Check Wi-Fi password"
            }
            .into());
        }
        Ok(Some(Self {
            network,
            time_server,
            password,
            encrypted,
        }))
    }
    pub fn inspect_file(store: &impl Store, path: &Path, inspect: bool) -> Result<Option<Self>> {
        let input = reset_entry(path, FORM, MAX, inspect)?;
        if input.is_empty() {
            Ok(None)
        } else {
            Self::inspect(store, &input)
        }
    }
    pub fn save(&self, store: &impl Store) -> Result<()> {
        let value = store.seal(
            SPACE,
            &context(&self.network, self.time_server),
            &self.password,
        )?;
        let server = self
            .time_server
            .map(|ip| ip.to_string())
            .unwrap_or_default();
        let text = json!({"version": 1, "wifi": {
            "ssid": self.network, "password": value, "time_server": server,
        }})
        .to_string();
        // Check the sealed proposal before replacing a working credential.
        let matches = |s: Self| {
            s.encrypted
                && s.network == self.network
                && s.time_server == self.time_server
                && s.password == self.password
        };
        if !Self::inspect(store, text.as_bytes())?.is_some_and(matches) {
            return Err("Cannot check password".into());
        }
        store.replace(KEY, Some(text.as_bytes()))?;
        // A password-only edit can leave the same SSID and time server.
        // Both USB and phone setup must verify the committed record.
        if !Self::load(store)?.is_some_and(matches) {
            return Err("Cannot reload Wi-Fi".into());
        }
        Ok(())
    }
    pub fn load(store: &impl Store) -> Result<Option<Self>> {
        let Some(data) = store.read(KEY)? else {
            return Ok(None);
        };
        Self::inspect(store, &data)?
            .filter(|s| s.encrypted)
            .map(Some)
            .ok_or_else(|| "Invalid Wi-Fi record".into())
    }
}
