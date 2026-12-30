//! A review holds the exact server and approved roles. The enrollment
//! retains the token. There is no text sentinel or credential in a review.
use super::{Secret, enrollment::ASSIGN, take_field};
use crate::prelude::*;

pub enum Proposal {
    Forget,
    Assign(Assignments),
}

/// Keep an omitted lighting group distinct from an explicitly cleared group
/// in the stored record. The review can only display validated assignments.
pub struct Assignments {
    origin: Secret<String>,
    switches: Vec<Link>,
    lighting: Option<Vec<Link>>,
}

struct Link {
    role: String,
    id: Secret<String>,
}

impl Assignments {
    pub(super) fn new(origin: &str, mut doc: Json) -> Result<Self> {
        let switches = take_group(doc["switches"].take())?;
        let lighting = doc
            .get_mut("lighting_scenes")
            .map(|links| take_group(links.take()))
            .transpose()?;
        Ok(Self {
            origin: Secret::new(origin.into()),
            switches,
            lighting,
        })
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn links(&self) -> impl Iterator<Item = (&str, &str)> {
        self.switches
            .iter()
            .chain(self.lighting.as_deref().unwrap_or_default())
            .map(|link| (link.role.as_str(), link.id.as_str()))
    }

    pub(super) fn encode(&self, sealed: &str) -> Result<Secret<Vec<u8>>> {
        #[derive(Serialize)]
        struct Saved<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            allow_http: Option<bool>,
            #[serde(skip_serializing_if = "Option::is_none")]
            lighting_scenes: Option<Group<'a>>,
            origin: &'a str,
            sealed: &'a str,
            switches: Group<'a>,
        }
        let record = Saved {
            allow_http: self.origin.starts_with("http://").then_some(true),
            lighting_scenes: self.lighting.as_deref().map(Group),
            origin: self.origin(),
            sealed,
            switches: Group(&self.switches),
        };
        serde_json::to_vec(&record)
            .map(Secret::new)
            .map_err(|_| ASSIGN.into())
    }
}

fn take_group(group: Json) -> Result<Vec<Link>> {
    let Json::Object(rows) = group else {
        return Err(ASSIGN.into());
    };
    let mut links = Vec::with_capacity(rows.len());
    for (role, mut row) in rows {
        let id = take_field(&mut row, "entity_id").ok_or(ASSIGN)?;
        links.push(Link { role, id });
    }
    Ok(links)
}

/// Borrow the approved fields directly while writing the storage record.
struct Group<'a>(&'a [Link]);

impl Serialize for Group<'_> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        #[derive(Serialize)]
        struct Entry<'a> {
            entity_id: &'a str,
        }
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for link in self.0 {
            map.serialize_entry(
                &link.role,
                &Entry {
                    entity_id: &link.id,
                },
            )?;
        }
        map.end()
    }
}
