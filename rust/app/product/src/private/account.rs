//! Home Assistant account setup. USB and Webmin use the same enrollment,
//! role checks and local approval. Proposals contain no credentials.
use super::*;
use crate::config::{
    self,
    roles::{self, Roles},
};
mod enrollment;
mod files;
mod proposal;
pub use enrollment::{Enrollment, Verified};
pub use files::{configuration, describe, render, render_document};
use media_clients::{
    assistant::{self as ha, Choice, Choices, Outcome, ReadError, Reading},
    http::{self, Server},
};
pub use proposal::{Assignments, Proposal};

pub const LIVE: &str = "home_assistant.jsonc";
pub const EXAMPLE: &str = "home_assistant.template.jsonc";
pub const TOKEN_FILE: &str = "home_assistant_token_entry.json";
pub const TOKEN_TEMPLATE: &str =
    include_str!("../../../../../modules/ha_enrollment/home_assistant_token_entry.template.json");
pub const ENTRY_LIMIT: usize = 2048;
pub const RECORD: Record = Record::blob("ha_cfg", "account_v1", 12288);
const SPACE: &str = "ha_key";

pub trait Access: Store {
    fn local(&self, _host: &str) -> bool {
        false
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
fn unlock(store: &impl Store, origin: &str, sealed: &str) -> Result<Secret<String>> {
    let token = store.open(SPACE, origin, sealed, 1024)?;
    if !http::valid_token(&token) {
        return Err("Invalid token".into());
    }
    Ok(token)
}

#[derive(Clone)]
pub struct Account {
    pub origin: String,
    sealed: String,
    pub entities: Vec<String>,
    pub lighting: BTreeMap<String, String>,
}
impl Account {
    pub fn load(store: &impl Store, roles: &Roles) -> Result<Option<Self>> {
        let Some(doc) = saved(store)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            origin: checked_origin(&doc)?.to_owned(),
            sealed: doc["sealed"]
                .as_str()
                .ok_or("Missing saved token")?
                .to_owned(),
            entities: roles::resolve(&roles.switches, &doc)?.entities,
            lighting: roles::lighting_links(roles, &doc)?,
        }))
    }
    pub fn unlock(&self, store: &impl Store) -> Result<Secret<String>> {
        unlock(store, &self.origin, &self.sealed)
    }
    pub fn linked(&self, id: &str) -> bool {
        ha::accessory(id) && self.entities.iter().any(|v| v == id)
    }
    pub fn connect(self, access: &impl Access) -> Result<SwitchClient> {
        let session = ha::Session::new(access.endpoint(&self.origin)?);
        Ok(SwitchClient {
            account: self,
            session,
        })
    }
}

pub struct SwitchClient {
    pub account: Account,
    session: ha::Session,
}
impl SwitchClient {
    pub fn disconnect(&mut self) {
        self.session.reset();
    }
    pub fn read(&mut self, store: &impl Store, id: &str) -> Reading {
        if !self.account.linked(id) {
            return Err(ReadError::Entity("Unlinked switch"));
        }
        let token = self
            .account
            .unlock(store)
            .map_err(|_| ReadError::Session("Check saved authorization"))?;
        self.session.read(&token, id)
    }
    pub fn write(&mut self, store: &impl Store, id: &str, on: bool) -> Outcome {
        if !self.account.linked(id) {
            return Outcome::StopEntity;
        }
        let Ok(token) = self.account.unlock(store) else {
            return Outcome::StopSession;
        };
        self.session.write(&token, id, on, || {})
    }
    pub fn activate_scene(&mut self, store: &impl Store, role: &str) -> Outcome {
        let Some(id) = self.account.lighting.get(role).filter(|v| ha::scene(v)) else {
            return Outcome::StopEntity;
        };
        let Ok(token) = self.account.unlock(store) else {
            return Outcome::StopSession;
        };
        self.session.write(&token, id, true, || {})
    }
    pub fn ir(&mut self, store: &impl Store, id: &str, group: &str, key: &str) -> Outcome {
        let Ok(token) = self.account.unlock(store) else {
            return Outcome::StopEntity;
        };
        self.session.ir(&token, id, group, key)
    }
    pub fn commands(&mut self, store: &impl Store, id: &str) -> Option<http::Response> {
        let token = self.account.unlock(store).ok()?;
        self.session.commands(&token, id).ok()
    }
}
