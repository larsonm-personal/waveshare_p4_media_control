//! USB template, live mirror and the read-only editor summary. The saved
//! token and sealed handle never enter any of these outputs.
use super::*;

pub fn configuration(store: &impl Store, roles: &Roles, blank: bool) -> Result<Json> {
    let mut result = json!({"origin":"","switches":{}});
    let mut ids = vec![String::new(); roles.switches.len()];
    let mut lighting = BTreeMap::new();
    if !blank && let Some(doc) = saved(store)? {
        let origin = checked_origin(&doc)?;
        ids = roles::resolve(&roles.switches, &doc)?.entities;
        lighting = roles::lighting_links(roles, &doc)?;
        result["origin"] = origin.into();
        if origin.starts_with("http://") {
            result["allow_http"] = true.into();
        }
    }
    for (role, entity) in roles.switches.iter().zip(ids) {
        result["switches"][&role.id] = json!({"entity_id":entity});
    }
    for role in roles.lighting.keys() {
        result["lighting_scenes"][role] =
            json!({"entity_id":lighting.remove(role).unwrap_or_default()});
    }
    Ok(result)
}

pub fn render_document(doc: &Json, blank: bool) -> String {
    let mut text = if blank {
        "// Copy to home_assistant.jsonc and edit before ejecting.\n"
    } else {
        "// Clear the server and all IDs to request removal on the puck.\n"
    }
    .to_owned();
    text.push_str(concat!(
        "// Put a token in home_assistant_token_entry.json. Prefer https://.\n",
        "// On a trusted LAN only, add \"allow_http\": true to send an unencrypted token to an IPv4 address.\n",
        "// Use switch.* or light.* for accessories. Protected outlets need switch.*. Blank unlinks.\n",
    ));
    if doc.contains("lighting_scenes") {
        text.push_str("// Link only scene.* presets you have reviewed for lighting. Activation runs every action in HA.\n");
    }
    text.push_str(&doc.pretty());
    text.push('\n');
    text
}
pub fn render(store: &impl Store, roles: &Roles, blank: bool) -> Result<String> {
    Ok(render_document(&configuration(store, roles, blank)?, blank))
}
pub fn describe(store: &impl Store, roles: &Roles) -> Json {
    let mut info = Json::object();
    let config = configuration(store, roles, false).unwrap_or_else(|_| {
        info["invalid"] = true.into();
        configuration(store, roles, true).expect("Blank view never reads storage")
    });
    info["enrolled"] = (info.contains("invalid") || config["origin"] != "").into();
    info["origin"] = config["origin"].clone();
    let mut rows = Vec::with_capacity(roles.switches.len() + roles.lighting.len());
    for role in &roles.switches {
        rows.push(json!({
            "id":role.id,
            "label":role.label,
            "guarded":role.guarded,
            "entity_id":config["switches"][&role.id]["entity_id"]
        }));
    }
    for (role, label) in &roles.lighting {
        rows.push(json!({
            "id":role,
            "label":label,
            "lighting":true,
            "entity_id":config["lighting_scenes"][role]["entity_id"]
        }));
    }
    info["roles"] = Json::Array(rows);
    if cfg!(feature = "ota") {
        info["simulation"] = true.into();
    }
    info
}
