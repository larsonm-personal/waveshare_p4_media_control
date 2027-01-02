//! Home Assistant account setup. USB and Webmin use the same enrollment,
//! role checks and local approval. Proposals contain no credentials.
use super::*;
use puck_config::{
    self as config,
    roles::{self, Roles},
};
use puck_policy::assistant::Binding;
use std::sync::Arc;
mod enrollment;
mod files;
mod proposal;
use assistant_client::{self as ha, Choice, Choices, Reading, RequestError, ServiceResult};
pub use enrollment::{Enrollment, Verified};
pub use files::{configuration, describe, render, render_document};
use media_transport::http::{self, Server};
pub use proposal::{Assignments, Proposal};

pub const LIVE: &str = "home_assistant.jsonc";
pub const EXAMPLE: &str = "home_assistant.template.jsonc";
pub const TOKEN_FILE: &str = "home_assistant_token_entry.json";
pub const TOKEN_TEMPLATE: &str =
    include_str!("../../../../modules/ha_enrollment/home_assistant_token_entry.template.json");
pub const ENTRY_LIMIT: usize = 2048;
pub const RECORD: Record = Record::blob("ha_cfg", "account_v1", 12288);
pub(super) const SPACE: &str = "ha_key";

pub trait Access: Store {
    /// Only a live station can authorize a local, unencrypted origin.
    fn station(&self) -> Option<puck_policy::network::Station> {
        None
    }
    fn endpoint(&self, origin: &str) -> Result<Server> {
        ha::server(origin, true).ok_or_else(|| "Invalid HA address".into())
    }
    fn lookup(&self, origin: &str, token: &str, choices: Choices) -> Result<Vec<Choice>> {
        choices
            .discover(self.endpoint(origin)?, token)
            .map_err(String::from)
    }
}

fn saved(store: &impl Store) -> Result<Option<Json>> {
    let Some(bytes) = store.read(RECORD)? else {
        return Ok(None);
    };
    Json::parse(bytes)
        .filter(Json::is_object)
        .map(Some)
        .ok_or_else(|| "Invalid HA record".into())
}
fn checked_origin(doc: &Json) -> Result<&str> {
    let origin = doc["origin"].text();
    ha::server(origin, doc["allow_http"].enabled()).ok_or("Invalid HA address")?;
    Ok(origin)
}
// A plain HTTP origin has no certificate. Bind its sealed token to the
// approved SSID and subnet, including the mask but excluding the puck's
// own host bits. Nothing from this context is added to USB files or reports.
fn context(access: &impl Access, origin: &str) -> Result<String> {
    let server = ha::server(origin, true).ok_or("Invalid HA address")?;
    if server.tls {
        return Ok(origin.to_owned());
    }
    let station = access
        .station()
        .filter(|s| s.local(&server.host))
        .ok_or("HTTP needs an approved address on this Wi-Fi.")?;
    let mask = u32::from_be_bytes(station.mask);
    let network = u32::from_be_bytes(station.address) & mask;
    Ok(format!(
        "{origin}\n{network:08x}/{mask:08x}\n{}",
        station.ssid
    ))
}

fn unlock(store: &impl Store, context: &str, sealed: &str) -> Result<Secret<String>> {
    let token = store.open(SPACE, context, sealed, 1024)?;
    if !http::valid_token(&token) {
        return Err("Invalid token".into());
    }
    Ok(token)
}

/// A slot is the index in the active public switch plan. Gaps are kept so
/// an unassigned role cannot cause a reading to shift to its neighbor.
pub struct BoundSwitch {
    pub role: String,
    pub entity: String,
}

/// One immutable snapshot per subscription. A worker shares only the
/// account and role bindings with the room. The token stays sealed.
pub struct Account {
    pub origin: String,
    sealed: String,
    pub switches: Vec<Option<BoundSwitch>>,
    pub lighting: BTreeMap<String, String>,
}
impl Account {
    pub fn load(store: &impl Store, roles: &Roles) -> Result<Option<Self>> {
        let Some(doc) = saved(store)? else {
            return Ok(None);
        };
        let origin = checked_origin(&doc)?.to_owned();
        let resolved = roles::resolve(&roles.switches, &doc)?;
        let switches = roles
            .switches
            .iter()
            .zip(resolved.entities)
            .map(|(name, entity)| {
                (!entity.is_empty()).then(|| BoundSwitch {
                    role: name.id.clone(),
                    entity,
                })
            })
            .collect();
        Ok(Some(Self {
            origin,
            sealed: doc["sealed"]
                .as_str()
                .ok_or("Missing saved token")?
                .to_owned(),
            switches,
            lighting: roles::lighting_links(roles, &doc)?,
        }))
    }
    pub fn unlock(&self, store: &impl Access) -> Result<Secret<String>> {
        unlock(store, &context(store, &self.origin)?, &self.sealed)
    }
    pub fn linked(&self, id: &str) -> bool {
        ha::accessory(id) && self.switches.iter().flatten().any(|s| s.entity == id)
    }
    pub fn bound_at(&self, slot: usize, role: &str) -> bool {
        matches!(self.switches.get(slot), Some(Some(link)) if link.role == role)
    }
    pub fn switch(&self, role: &str) -> Option<(usize, &BoundSwitch)> {
        for (slot, assignment) in self.switches.iter().enumerate() {
            if let Some(link) = assignment
                && link.role == role
            {
                return Some((slot, link));
            }
        }
        None
    }
    /// A queued write must still refer to the same public slot. The
    /// private entity stays with this account and its network worker.
    pub fn binding(&self, role: &str, switches: &[roles::Switch]) -> Option<(u32, Binding)> {
        let (index, link) = self.switch(role)?;
        let current = switches.get(index)?;
        if current.id != role {
            return None;
        }
        let binding = if ha::switch(&link.entity) {
            Binding::Switch
        } else if !current.guarded && ha::valid_id(&link.entity, "light.") {
            Binding::Light
        } else {
            return None;
        };
        Some((u32::try_from(index).ok()?, binding))
    }
    pub fn connect(self: &Arc<Self>, access: &impl Access) -> Result<SwitchClient> {
        let session = ha::Session::new(access.endpoint(&self.origin)?);
        Ok(SwitchClient {
            account: Arc::clone(self),
            session,
        })
    }
}

pub struct SwitchClient {
    pub account: Arc<Account>,
    session: ha::Session,
}
impl SwitchClient {
    pub fn disconnect(&mut self) {
        self.session.reset();
    }
    fn token(&self, store: &impl Access) -> std::result::Result<Secret<String>, RequestError> {
        self.account
            .unlock(store)
            .map_err(|_| RequestError::Session("Check saved authorization"))
    }
    pub fn read(&mut self, store: &impl Access, id: &str) -> Reading {
        if !self.account.linked(id) {
            return Err(RequestError::Entity("Unlinked switch"));
        }
        let token = self.token(store)?;
        self.session.read(&token, id)
    }
    pub fn write(
        &mut self,
        store: &impl Access,
        id: &str,
        on: bool,
        allowed: &dyn Fn() -> bool,
    ) -> ServiceResult {
        if !self.account.linked(id) {
            return Err(RequestError::Entity("Unlinked switch"));
        }
        let token = self.token(store)?;
        self.session.write(&token, id, on, allowed, || {})
    }
    pub fn activate_scene(
        &mut self,
        store: &impl Access,
        role: &str,
        allowed: &dyn Fn() -> bool,
    ) -> ServiceResult {
        let Some(id) = self.account.lighting.get(role).filter(|v| ha::scene(v)) else {
            return Err(RequestError::Entity("Unlinked scene"));
        };
        let token = self.token(store)?;
        self.session.write(&token, id, true, allowed, || {})
    }
    pub fn ir(
        &mut self,
        store: &impl Access,
        id: &str,
        group: &str,
        key: &str,
        allowed: &dyn Fn() -> bool,
    ) -> ServiceResult {
        let token = self.token(store)?;
        self.session.ir(&token, id, group, key, allowed)
    }
    pub fn emitters(
        &mut self,
        store: &impl Access,
    ) -> std::result::Result<Vec<Choice>, RequestError> {
        let token = self.token(store)?;
        self.session.emitters(&token)
    }
    pub fn commands(
        &mut self,
        store: &impl Access,
        id: &str,
    ) -> std::result::Result<Vec<u8>, RequestError> {
        let token = self.token(store)?;
        self.session.commands(&token, id)
    }
}
