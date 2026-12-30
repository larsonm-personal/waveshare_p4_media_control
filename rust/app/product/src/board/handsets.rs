//! Two distinct views. Editor previews validate user-supplied pairs.
//! The live view exports only labels, outlines and already selected art.
use super::{media::Files, settings::Settings};
use crate::prelude::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use puck_config::{files, handsets};
use puck_controller::live::{Dial, Handset, Loader};
use puck_storage::handsets::{self as installed, FACTORY};
use std::sync::Arc;

pub(super) fn loader(library: &Arc<installed::Library>) -> Loader {
    let library = Arc::clone(library);
    Box::new(move |role| {
        let _read = crate::device::timing::Span::new("readmap");
        let installed::Selection { profile, source } = library.load(role).ok()?;
        let identity = source.clone();
        Some(Handset {
            profile,
            current: Some(Arc::new(move || identity.valid())),
            svg: Arc::new(move || source.svg().ok()),
        })
    })
}

fn picture(svg: &str) -> String {
    const PREFIX: &str = "data:image/svg+xml;base64,";
    let mut url = String::with_capacity(PREFIX.len() + svg.len().div_ceil(3) * 4);
    url.push_str(PREFIX);
    STANDARD.encode_string(svg, &mut url);
    url
}
fn selection(wheel: &Json) -> Json {
    json!({
        "remotes": wheel["remotes"],
        "roku_ir": wheel["roku_ir"],
        "remote_min_button_px": wheel["display"]["remote_min_button_px"]
    })
}
fn preview(id: &str, map: &[u8], image: &[u8]) -> Result<Json> {
    let mut svg = std::str::from_utf8(image)
        .map_err(|_| "Invalid drawing")?
        .to_owned();
    let mut doc = installed::check(
        std::str::from_utf8(map).map_err(|_| "Invalid layout")?,
        &svg,
    )?;
    if doc["id"] != id {
        return Err("Handset folder does not match".into());
    }
    handsets::describe(&mut doc)?;
    installed::prepare(&mut doc, &mut svg, &Json::array())?;
    doc.set("picture", picture(&svg));
    Ok(doc)
}
impl Settings {
    pub fn drawings(&self, dial: &Dial) -> Result<Json> {
        let mut profiles = Json::object();
        for (role, _) in self.wheel()["remotes"].fields() {
            let Some(handset) = dial.panel.installed(role) else {
                continue;
            };
            let map = &handset.record.profile;
            let image = &map.image;
            let mut meta = json!({
                "file":"face.svg",
                "sha256":image.sha256,
                "width":image.width,
                "height":image.height,
                "source":image.source
            });
            if !image.reference.is_empty() {
                meta.set("reference", image.reference.clone());
            }
            let mut buttons = Vec::with_capacity(map.buttons.len());
            for (i, button) in map.buttons.iter().enumerate() {
                let polygon = map
                    .polygon(i)
                    .iter()
                    .map(|p| [p.x, p.y])
                    .collect::<Vec<_>>();
                buttons.push(json!({"label":button.label,"polygon":polygon}));
            }
            let image = (handset.record.svg)().ok_or("Remote image unavailable")?;
            let mut profile = json!({"name":map.name});
            profile["image"] = meta;
            profile["buttons"] = Json::Array(buttons);
            profile.set("picture", picture(&image));
            profiles[role] = profile;
        }
        let mut response = json!({"revision":self.revision()});
        response["profiles"] = profiles;
        Ok(response)
    }
    pub fn remote_menu(&self) -> Result<Json> {
        let mut profiles = Vec::new();
        for (path, map) in &self.media.files {
            let Some(id) = path
                .strip_prefix("remotes/")
                .and_then(|v| v.strip_suffix("/profile.jsonc"))
            else {
                continue;
            };
            if let Some(face) = self.media.files.get(&format!("remotes/{id}/face.svg"))
                && let Ok(doc) = preview(id, map, face)
            {
                profiles.push(doc);
            }
        }
        let mut originals = Json::object();
        for factory in FACTORY {
            let id = factory.id;
            let (map, svg) = factory.unpack()?;
            let files = &self.media.files;
            if files
                .get(&format!("remotes/{id}/profile.jsonc"))
                .map(Vec::as_slice)
                != Some(map.as_bytes())
                || files
                    .get(&format!("remotes/{id}/face.svg"))
                    .map(Vec::as_slice)
                    != Some(svg.as_bytes())
            {
                let mut original = json!({"version":self.revision()});
                original["profile"] = preview(id, map.as_bytes(), svg.as_bytes())?;
                originals[id] = original;
            }
        }
        let mut response = Json::object();
        response["selected"] = selection(self.wheel());
        response["defaults"] = selection(&files::factory().wheel);
        response["originals"] = originals;
        response["profiles"] = Json::Array(profiles);
        Ok(response)
    }
    pub fn edit_remotes(&mut self, form: &Json) -> Result<bool> {
        if form["previous"] != selection(self.wheel()) {
            return Ok(false);
        }
        let selected = &form["selected"];
        let remotes = &selected["remotes"];
        if !remotes.is_object()
            || selected.fields().count() != 3
            || !selected.contains("roku_ir")
            || !selected.contains("remote_min_button_px")
        {
            return Err("Bad selection".into());
        }
        let mut next = self.wheel().clone();
        next["remotes"] = remotes.clone();
        next["display"]["remote_min_button_px"] = selected["remote_min_button_px"].clone();
        if selected["roku_ir"].is_null() {
            next.as_object_mut().unwrap().remove("roku_ir");
        } else {
            next["roku_ir"] = selected["roku_ir"].clone();
        }
        let mut changes = Files::new();
        if let Some(repairs) = form.get("restore") {
            if !repairs.is_object() {
                return Ok(false);
            }
            for (id, revision) in repairs.fields() {
                if revision != self.revision() || !remotes.fields().any(|(_, c)| c["profile"] == id)
                {
                    return Ok(false);
                }
                let Ok(factory) = installed::Factory::get(id) else {
                    return Ok(false);
                };
                let (map, svg) = factory.unpack()?;
                changes.insert(format!("remotes/{id}/profile.jsonc"), map.into_bytes());
                changes.insert(format!("remotes/{id}/face.svg"), svg.into_bytes());
            }
        }
        self.apply(&next, changes)?;
        Ok(true)
    }
}
