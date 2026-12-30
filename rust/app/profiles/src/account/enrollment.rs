//! Link selection for the USB and Webmin enrollment flows. Only an
//! approved proposal may be applied to the private account record.
use super::*;

const CHECK: &str = "Check HA server and token";
pub(super) const ASSIGN: &str = "Check HA assignments";

#[derive(Default)]
pub struct Enrollment {
    verified: Option<Verified>,
}

/// Only a successful lookup creates a session. Discovery can read the
/// result, but may neither replace the origin nor take the token.
pub struct Verified {
    origin: String,
    context: String,
    token: Secret<String>,
    choices: Vec<Choice>,
}

impl Verified {
    pub fn origin(&self) -> &str {
        &self.origin
    }
    pub fn choices(&self) -> &[Choice] {
        &self.choices
    }

    pub fn select(
        &self,
        access: &impl Store,
        roles: &Roles,
        mut selected: Json,
    ) -> Result<Assignments> {
        roles::check(roles, &mut selected)?;
        self.assignments(access, selected)
    }
    fn assignments(&self, access: &impl Store, selected: Json) -> Result<Assignments> {
        let previous = saved(access)?.unwrap_or_default();
        for (group, links) in selected.fields() {
            for (role, link) in links.fields() {
                let id = link["entity_id"].text();
                if self
                    .choices
                    .iter()
                    .any(|s| s.id == id && s.state != "unavailable")
                {
                    continue;
                }
                // Only an unchanged assignment on the same server may stay offline.
                if previous["origin"] != self.origin || previous[group][role] != *link {
                    return Err(ASSIGN.into());
                }
            }
        }
        Assignments::new(&self.origin, selected)
    }
}

impl Enrollment {
    pub fn discard(&mut self) {
        self.verified = None;
    }

    pub fn refresh(&mut self, access: &impl Access, origin: &str) -> Result<&Verified> {
        let current = self
            .verified
            .as_mut()
            .filter(|v| v.origin == origin)
            .ok_or(CHECK)?;
        if current.context != context(access, origin)? {
            return Err("Network changed. Review Home Assistant again.".into());
        }
        current.choices = access.lookup(origin, &current.token, Choices::Switches)?;
        Ok(current)
    }
    pub fn connect(
        &mut self,
        access: &impl Access,
        address: &str,
        supplied: &str,
        allow_http: bool,
    ) -> Result<&Verified> {
        self.discard();
        let address = address.strip_suffix('/').unwrap_or(address);
        ha::server(address, allow_http).ok_or(CHECK)?;
        let context = context(access, address)?;
        let token = if supplied.is_empty() {
            let doc = saved(access)?
                .filter(|v| v["origin"] == address)
                .ok_or(CHECK)?;
            unlock(access, &context, doc["sealed"].text()).map_err(|_| CHECK)?
        } else if supplied.starts_with("sealed:") {
            unlock(access, &context, supplied).map_err(|_| CHECK)?
        } else {
            let plain = supplied.strip_prefix("plain:").unwrap_or(supplied);
            if !http::valid_token(plain) {
                return Err(CHECK.into());
            }
            Secret::new(plain.to_owned())
        };
        let choices = access.lookup(address, &token, Choices::Switches)?;
        Ok(self.verified.insert(Verified {
            origin: address.into(),
            context,
            token,
            choices,
        }))
    }
    pub fn check(&mut self, access: &impl Access, input: &mut String) -> Option<Json> {
        self.discard();
        let request = config::local(input.as_bytes(), false);
        input.zeroize();
        let mut request = request.ok()?;
        let token = take_field(&mut request, "token")?;
        if request.fields().count() != 2 {
            return None;
        }
        match self.connect(access, request["origin"].as_str()?, &token, false) {
            Ok(current) => {
                let mut rows = Vec::with_capacity(current.choices.len());
                for item in &current.choices {
                    rows.push(json!({
                        "entity_id":item.id,
                        "name":item.name,
                        "state":item.state
                    }));
                }
                let mut result = Json::object();
                result["switches"] = Json::Array(rows);
                Some(result)
            }
            Err(e) if e == CHECK => None,
            Err(e) => Some(json!({"error":e})),
        }
    }
    pub fn stage(&self, access: &impl Store, roles: &Roles, selected: Json) -> Result<Proposal> {
        if selected == json!({"disconnect":true}) {
            return if access.read(RECORD)?.is_none() {
                Err(CHECK.into())
            } else {
                Ok(Proposal::Forget)
            };
        }
        let current = self.verified.as_ref().ok_or(CHECK)?;
        current
            .select(access, roles, selected)
            .map(Proposal::Assign)
    }

    pub fn stage_files(
        &mut self,
        access: &impl Access,
        roles: &Roles,
        file: &str,
        entry: &[u8],
    ) -> Result<Option<Proposal>> {
        self.discard();
        let token = if !entry.is_empty() {
            let mut entry = config::local(entry, false).map_err(|_| "Invalid token file")?;
            let token = take_field(&mut entry, "token").ok_or("Invalid token file")?;
            if entry.fields().count() != 2 || entry["version"] != 1 {
                return Err("Invalid token file".into());
            }
            token
        } else {
            Secret::default()
        };
        let invalid = "Invalid HA settings";
        let mut doc = config::local(file, true).map_err(|_| invalid)?;
        let current = configuration(access, roles, false).map_err(|_| invalid)?;
        if token.is_empty() && doc == current {
            return Ok(None);
        }
        let row = doc.as_object_mut().ok_or(invalid)?;
        let origin = row.remove("origin").ok_or(invalid)?;
        let address = origin.as_str().ok_or(invalid)?;
        let allow = match row.remove("allow_http") {
            Some(v) => v.as_bool().ok_or(invalid)?,
            None => false,
        };
        roles::check(roles, &mut doc).map_err(|_| invalid)?;
        if address.is_empty() {
            if doc.fields().any(|(_, v)| v.fields().next().is_some()) || !token.is_empty() {
                return Err("Enter HA server".into());
            }
            return Ok((current["origin"] != "").then_some(Proposal::Forget));
        }
        let verified = self.connect(access, address, &token, allow)?;
        Ok(Some(Proposal::Assign(verified.assignments(access, doc)?)))
    }
    pub fn apply(&mut self, store: &impl Access, proposal: Proposal) -> Result<()> {
        let Proposal::Assign(selected) = proposal else {
            store.replace(RECORD, None)?;
            self.discard();
            return Ok(());
        };
        let current = self
            .verified
            .as_mut()
            .filter(|session| session.origin == selected.origin())
            .ok_or(CHECK)?;
        if current.context != context(store, &current.origin)? {
            self.discard();
            return Err("Network changed. Review Home Assistant again.".into());
        }
        let sealed = store.seal(SPACE, &current.context, &current.token)?;
        current.token.zeroize();
        match unlock(store, &current.context, &sealed) {
            Ok(token) => current.token = token,
            Err(error) => {
                self.discard();
                return Err(error);
            }
        }
        let bytes = selected.encode(&sealed)?;
        if bytes.len() > RECORD.limit {
            return Err("HA settings too large".into());
        }
        store.replace(RECORD, Some(&bytes))
    }
}
