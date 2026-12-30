//! Resolve public role names to private Home Assistant assignments. The
//! switch plan has no access to credentials or private entity identifiers.
use crate::prelude::*;
use media_clients::assistant as ha;
pub use puck_policy::switches::{
    GroupRefs, Phase, PhaseError, Phases, Plan, Resolved, Roles, Switch, Target,
};

pub fn read(doc: &Json) -> Result<Resolved> {
    super::validation::resolve(doc, |writer, value| writer.switch_plan(value))
}

#[derive(Serialize, Debug, Default, Clone)]
pub struct Links {
    pub entities: Vec<String>,
    pub unused: usize,
}

pub fn resolve(switches: &[Switch], account: &Json) -> Result<Links> {
    let mut result = Links {
        entities: vec![String::new(); switches.len()],
        unused: 0,
    };
    if !account.is_object() {
        return Err("Expected a home_assistant object.".into());
    }
    let Some(links) = account.get("switches") else {
        return Ok(result);
    };
    let links = links
        .as_object()
        .ok_or("Expected an object at home_assistant.switches.")?;
    result.unused = links.len();
    let mut assigned = BTreeSet::new();
    for (index, role) in switches.iter().enumerate() {
        let Some(link) = links.get(&role.id) else {
            continue;
        };
        let id = link["entity_id"].text();
        if !ha::accessory(id) || role.guarded && !ha::switch(id) {
            return Err(format!(
                "Invalid Home Assistant entity_id for {}.",
                role.label
            ));
        }
        if !assigned.insert(id) {
            return Err(format!(
                "Duplicate Home Assistant switch assignment for {}.",
                role.label
            ));
        }
        result.entities[index] = id.to_owned();
        result.unused -= 1;
    }
    Ok(result)
}

pub fn lighting_links(roles: &Roles, account: &Json) -> Result<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    let Some(links) = account.get("lighting_scenes") else {
        return Ok(result);
    };
    let mut assigned = BTreeSet::new();
    for (role, link) in links
        .as_object()
        .ok_or("Expected lighting scene assignments.")?
    {
        if !roles.lighting.contains_key(role) {
            continue;
        }
        let id = link["entity_id"].text();
        if !ha::scene(id) || !assigned.insert(id) {
            return Err("Choose distinct lighting scenes.".into());
        }
        result.insert(role.clone(), id.into());
    }
    Ok(result)
}
/// A new assignment must name a public role. A stored account is
/// allowed to outlive a public wheel and can contain unused roles.
pub fn check(roles: &Roles, doc: &mut Json) -> Result<()> {
    if !doc.contains("switches") {
        return Err("Expected switch assignments.".into());
    }
    for (name, links) in doc.as_object_mut().ok_or("Expected switch assignments.")? {
        if !matches!(name.as_str(), "switches" | "lighting_scenes") {
            return Err("Unknown assignment group.".into());
        }
        let rows = links.as_object_mut().ok_or("Unknown assignment group.")?;
        for row in rows.values() {
            if !row.as_object().is_some_and(|r| r.len() == 1) || !row["entity_id"].is_string() {
                return Err("Expected a single entity ID.".into());
            }
        }
        rows.retain(|_, link| link["entity_id"] != "");
    }
    if resolve(&roles.switches, doc)?.unused > 0
        || lighting_links(roles, doc)?.len() != doc["lighting_scenes"].fields().count()
    {
        return Err("Unknown Home Assistant role.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guarded_outlets_and_private_links() {
        let roles = Roles {
            switches: vec![
                Switch {
                    id: "sub".into(),
                    label: "Sub".into(),
                    guarded: true,
                },
                Switch {
                    id: "lamp".into(),
                    ..Default::default()
                },
            ],
            lighting: BTreeMap::from([("film".into(), "Movie".into())]),
        };
        let mut v = json!({"switches":{"sub":{"entity_id":"light.x"}}});
        assert!(check(&roles, &mut v).is_err());
        v["switches"]["sub"]["entity_id"] = "switch.x".into();
        v["switches"]["lamp"] = v["switches"]["sub"].clone();
        assert!(check(&roles, &mut v).is_err());
        v["switches"]["lamp"]["entity_id"] = "".into();
        v["lighting_scenes"] = json!({"film":{"entity_id":"scene.movie"}});
        check(&roles, &mut v).unwrap();
        assert!(!v["switches"].contains("lamp"));
        v["switches"]["retired"] = json!({"entity_id":"switch.y"});
        assert_eq!(resolve(&roles.switches, &v).unwrap().unused, 1);
        assert!(check(&roles, &mut v).is_err());
    }
}
