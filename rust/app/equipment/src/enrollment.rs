//! Account checks run on the same worker as switch observations. The
//! room checks the original approval before it may consume a change.
use crate::{Job, Op, Reply, Response, prelude::*, setup::Purpose};
use puck_config::roles::Roles;
use puck_profiles::{
    Secret,
    account::{Access, Account, Assignments, Enrollment, Proposal, Verified},
};
use std::sync::{Arc, Mutex};

/// The browser can retry a failed read without resubmitting its token.
/// The room drops this handle on cancellation and never locks it for I/O.
#[derive(Clone)]
pub struct Session(Arc<Mutex<Enrollment>>);

/// Preserve the difference between an omitted and an empty lighting list.
#[derive(Default)]
pub struct Selection {
    pub switches: BTreeMap<String, String>,
    pub lighting: Option<BTreeMap<String, String>>,
}

impl Selection {
    // The profile validator accepts the same layout as the saved USB file.
    fn document(&self) -> Json {
        fn group(links: &BTreeMap<String, String>) -> Json {
            let mut rows = Json::object();
            for (role, entity) in links {
                rows[role] = json!({"entity_id": entity});
            }
            rows
        }
        let mut doc = Json::object();
        doc["switches"] = group(&self.switches);
        if let Some(lighting) = &self.lighting {
            doc["lighting_scenes"] = group(lighting);
        }
        doc
    }
}

#[derive(Clone, Copy)]
pub enum Review {
    Preview,
    Assign,
}

impl Session {
    /// Each connect gets a new session. An older review cannot be applied
    /// with a token supplied for a later attempt at the same address.
    pub fn start(
        roles: &Roles,
        origin: String,
        token: Secret<String>,
        allow_http: bool,
    ) -> (Self, Job) {
        let session = Self(Arc::default());
        let job = Action::Connect {
            session: session.clone(),
            origin,
            token,
            allow_http,
        }
        .job(roles);
        (session, job)
    }

    pub fn select(
        &self,
        roles: &Roles,
        origin: String,
        selection: Selection,
        review: Review,
    ) -> Job {
        Action::Select {
            session: self.clone(),
            origin,
            selection,
            review,
        }
        .job(roles)
    }
}

pub fn import(roles: &Roles, file: Vec<u8>, token: Secret<Vec<u8>>) -> Job {
    Action::Import { file, token }.job(roles)
}

enum Action {
    Connect {
        session: Session,
        origin: String,
        token: Secret<String>,
        allow_http: bool,
    },
    Select {
        session: Session,
        origin: String,
        selection: Selection,
        review: Review,
    },
    Import {
        file: Vec<u8>,
        token: Secret<Vec<u8>>,
    },
}

impl Action {
    fn job(self, roles: &Roles) -> Job {
        Job::new(Op::Enroll(Box::new(Request {
            roles: roles.clone(),
            action: self,
        })))
    }
}

pub struct Request {
    roles: Roles,
    action: Action,
}

/// Only a successful assignment check or USB import creates a change.
/// Dropping it without a current approval leaves the account untouched.
pub struct Change {
    session: Session,
    proposal: Proposal,
}

impl Change {
    pub fn apply(self, store: &impl Access) -> Result<()> {
        self.session.0.lock().unwrap().apply(store, self.proposal)
    }
}

impl Request {
    pub(crate) fn purpose(&self) -> Purpose {
        match self.action {
            Action::Connect { .. }
            | Action::Select {
                review: Review::Preview,
                ..
            } => Purpose::Account,
            Action::Select {
                review: Review::Assign,
                ..
            } => Purpose::Assign,
            Action::Import { .. } => Purpose::Usb,
        }
    }

    pub(crate) fn inspect(&self, store: &impl Access) -> Response {
        match self.evaluate(store) {
            Ok(reply) => Response::reply(reply),
            Err(error) => Response::failed(error),
        }
    }

    fn evaluate(&self, store: &impl Access) -> Result<Reply> {
        match &self.action {
            Action::Connect {
                session,
                origin,
                token,
                allow_http,
            } => {
                let mut enrollment = session.0.lock().unwrap();
                let verified = enrollment.connect(store, origin, token, *allow_http)?;
                choices(store, verified, &self.roles).map(Reply::Public)
            }
            Action::Select {
                session,
                origin,
                selection,
                review,
            } => {
                let mut enrollment = session.0.lock().unwrap();
                let verified = enrollment
                    .refresh(store, origin)
                    .map_err(|_| "Check the selected server and try again.")?;
                let selected = verified
                    .select(store, &self.roles, selection.document())
                    .map_err(|_| "Check the selected devices in Home Assistant.")?;
                match review {
                    Review::Assign => Ok(Reply::Account(Box::new(Change {
                        session: session.clone(),
                        proposal: Proposal::Assign(selected),
                    }))),
                    Review::Preview => Ok(Reply::Public(preview(verified, &selected))),
                }
            }
            Action::Import { file, token } => {
                let file = std::str::from_utf8(file).map_err(|_| "Invalid HA settings")?;
                let mut enrollment = Enrollment::default();
                let Some(proposal) = enrollment.stage_files(store, &self.roles, file, token)?
                else {
                    return Ok(Reply::Empty);
                };
                Ok(Reply::Account(Box::new(Change {
                    session: Session(Arc::new(Mutex::new(enrollment))),
                    proposal,
                })))
            }
        }
    }
}

fn preview(verified: &Verified, selected: &Assignments) -> Json {
    let mut states = Json::object();
    for (role, entity) in selected.links() {
        if let Some(choice) = verified.choices().iter().find(|c| c.id == entity) {
            states.set(role, choice.state.as_str());
        }
    }
    let mut result = Json::object();
    result["states"] = states;
    result
}

fn choices(store: &impl puck_profiles::Store, session: &Verified, roles: &Roles) -> Result<Json> {
    let mut choices = Json::object();
    for item in session.choices() {
        let label = if item.name.is_empty() {
            &item.id
        } else {
            &item.name
        };
        choices[&item.id] = json!({"state":item.state,"label":label});
    }
    let mut assigned = Json::object();
    if let Some(account) = Account::load(store, roles)?
        && account.origin == session.origin()
    {
        for switch in account.switches.into_iter().flatten() {
            assigned[&switch.role] = Json::String(switch.entity);
        }
        for (role, id) in account.lighting {
            assigned[&role] = Json::String(id);
        }
    }
    let accessories: Vec<_> = roles
        .switches
        .iter()
        .filter(|s| !s.guarded)
        .map(|s| &s.id)
        .collect();
    let mut result = json!({"lighting":roles.lighting,"accessories":accessories});
    result["choices"] = choices;
    result["assigned"] = assigned;
    Ok(result)
}

#[cfg(test)]
mod tests;
