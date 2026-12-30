use super::*;
use serde::Deserialize;
pub const MAX: usize = 1024;
pub const FORM: &str =
    include_str!("../../../../modules/wifi_settings/wifi_password_entry.template.json");
pub const KEY: Record = Record {
    namespace: "wifi_cfg",
    name: "network_v1",
    limit: MAX,
    kind: Kind::Text,
};
const SPACE: &str = "wifi_key";

pub struct Settings {
    pub network: String,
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
        let Entry { version, mut wifi } =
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
        let network = mem::take(&mut wifi.ssid);
        if network.is_empty() && wifi.password.is_empty() {
            return Ok(None);
        }
        if network.is_empty() || network.len() > 32 || !printable(&network) {
            return Err("Invalid network name".into());
        }
        let encrypted = wifi.password.starts_with("sealed:");
        let password = if encrypted {
            store
                .open(SPACE, &network, &wifi.password, 63)
                .map_err(|_| "Cannot unlock password")?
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
        let value = store.seal(SPACE, &self.network, &self.password)?;
        let text = json!({"version":1,"wifi":{"ssid":self.network,"password":value}}).to_string();
        let ok = Self::inspect(store, text.as_bytes())?.is_some_and(|s| {
            s.encrypted && s.network == self.network && s.password == self.password
        });
        if !ok {
            return Err("Cannot check password".into());
        }
        store.replace(KEY, Some(text.as_bytes()))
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
