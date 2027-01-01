//! Public wheel documents shared by setup and the running room. A backup
//! deliberately carries no receiver authorization, accounts or artwork.
use super::same_ceiling;
use crate::prelude::*;
use crate::{
    Edit, Installed, files, local,
    wheel::{scene_fields, select},
};
use puck_policy::documents::{MAX_RECORD, ROOM};

const FORMAT: &str = "media-puck-settings-v1";

/// Pages have their own live device choices. The other sections only
/// depend on the installed document.
pub fn document(wheel: &Json, name: &str) -> Result<Json> {
    Ok(match name {
        "display" => wheel["display"].clone(),
        "scenes" => {
            let mut view = Json::object();
            view["scenes"] = wheel["scenes"].clone();
            view["bindings"] = scene_fields(wheel)?;
            view["groups"] = Json::Array(
                wheel["subscenes"]
                    .fields()
                    .map(|(id, g)| json!({"id":id,"label":g["label"]}))
                    .collect(),
            );
            view
        }
        "room" => {
            let mut view = Json::object();
            view["room"] = select(wheel, ROOM);
            view["scenes"] = Json::Array(
                wheel["scenes"]
                    .entries()
                    .iter()
                    .map(|s| json!({"id":s["id"],"label":s["label"]}))
                    .collect(),
            );
            view
        }
        _ => return Err("Unknown settings section".into()),
    })
}

pub fn backup(source: &Installed) -> Json {
    let mut wheel = (*source.wheel).clone();
    wheel["volume_ceiling_db"] = Json::Null;
    json!({"format": FORMAT, "wheel": wheel})
}

fn restore(input: &str) -> Result<Json> {
    if input.len() > MAX_RECORD + 256 {
        return Err("Use the original settings backup, up to 16640 bytes.".into());
    }
    let mut file = local(input, false)?;
    if file["format"] != FORMAT
        || !file.as_object().is_some_and(|m| m.len() == 2)
        || !file["wheel"].is_object()
    {
        return Err("Choose a Media puck settings backup.".into());
    }
    let wheel = file["wheel"].take();
    if !wheel.get("volume_ceiling_db").is_some_and(Json::is_null) {
        return Err("A backup cannot enable volume. Use Volume limit after setup.".into());
    }
    Ok(wheel)
}

/// Validate the complete proposal before displaying a local review. Only
/// the separate, receiver-specific volume form can grant volume control.
pub fn prepare(source: &Installed, name: &str, input: &str, revision: u64) -> Result<Edit> {
    let next = if name == "restore" {
        restore(input)?
    } else {
        let draft = files::replace(&source.wheel, name, input, revision, revision)?;
        if !same_ceiling(
            &draft["volume_ceiling_db"],
            &source.wheel["volume_ceiling_db"],
        ) {
            return Err("Use Volume limit on the paired receiver to change its ceiling.".into());
        }
        draft
    };
    Edit::new(source, &next)
}

/// Keep local prompts short and independent of user-controlled labels.
/// Never interpolate file content into a local confirmation prompt.
pub fn summary(before: &Json, after: &Json, section: &str) -> String {
    match section {
        "display" => {
            let a = &before["display"];
            let b = &after["display"];
            if a["dark_after_seconds"] != b["dark_after_seconds"] {
                format!(
                    "Display - screen off in {} s",
                    b["dark_after_seconds"].as_u64().unwrap_or(0)
                )
            } else if a["deep_sleep_after_minutes"] != b["deep_sleep_after_minutes"] {
                format!(
                    "Display - sleep in {} min",
                    b["deep_sleep_after_minutes"].as_u64().unwrap_or(0)
                )
            } else {
                "Display appearance".into()
            }
        }
        "scenes" => {
            let slots = (0..4)
                .filter(|&i| before["scenes"][i] != after["scenes"][i])
                .map(|i| (i + 1).to_string())
                .collect::<Vec<_>>();
            format!("Change scene slots {}", slots.join(", "))
        }
        "room" => if before["remotes"] != after["remotes"] {
            "Room and remote choices"
        } else if before["switches"] != after["switches"]
            || before["subscenes"] != after["subscenes"]
        {
            "Room switch assignments"
        } else if before["scene_worker"] != after["scene_worker"] {
            "Room scene timing"
        } else {
            "Room settings"
        }
        .into(),
        _ => "Change puck settings".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::factory;

    #[test]
    fn backup_keeps_public_assignments_and_removes_volume_authority() {
        let mut wheel = (*factory().wheel).clone();
        wheel["volume_ceiling_db"] = json!(-30.0);
        let installed = Installed::new(&wheel).unwrap();
        let mut copy = backup(&installed);
        let change = prepare(&installed, "restore", &copy.to_string(), 7).unwrap();
        assert!(change.matches(&wheel));
        assert_eq!(change.next.wheel["volume_ceiling_db"], Json::Null);
        assert_eq!(change.next.wheel["remotes"], wheel["remotes"]);
        assert_eq!(change.next.wheel["scenes"], wheel["scenes"]);
        assert_eq!(installed.wheel["volume_ceiling_db"], -30.0);
        copy["wheel"]["volume_ceiling_db"] = json!(-35);
        assert!(prepare(&installed, "restore", &copy.to_string(), 7).is_err());
    }

    #[test]
    fn only_complete_known_backups_are_accepted() {
        let saved = factory();
        let text = backup(saved).to_string();
        let edit = prepare(saved, "restore", &text, 1).unwrap();
        assert!(edit.writes.is_empty());
        for bad in [
            text.replace(FORMAT, "future"),
            text.replacen('{', r#"{"format":"duplicate","#, 1),
            text.replacen('{', r#"{"credentials":{},"#, 1),
            text.replacen(r#""wheel":{"#, r#""wheel":{"private":1,"#, 1),
            text[..text.len() - 1].to_owned(),
            format!("{text}{}", " ".repeat(MAX_RECORD)),
        ] {
            assert!(prepare(saved, "restore", &bad, 1).is_err());
        }
    }

    #[test]
    fn local_summary_only_shows_numbers_and_fixed_labels() {
        let saved = files::factory();
        let mut draft = (*saved.wheel).clone();
        draft["display"]["dark_after_seconds"] = json!(120);
        draft["scenes"][0]["label"] = json!("Distracting text");
        assert_eq!(
            summary(&saved.wheel, &draft, "display"),
            "Display - screen off in 120 s"
        );
        assert_eq!(
            summary(&saved.wheel, &draft, "scenes"),
            "Change scene slots 1"
        );
    }

    #[test]
    fn each_form_round_trips_and_room_cannot_override_a_limit() {
        let saved = factory();
        for name in ["display", "scenes", "room"] {
            let section = document(&saved.wheel, name).unwrap();
            let value = if name == "display" {
                &section
            } else {
                &section[name]
            };
            let edit = prepare(saved, name, &value.to_string(), 1).unwrap();
            assert!(edit.writes.is_empty(), "{name}");
        }
        let mut room = document(&saved.wheel, "room").unwrap()["room"].take();
        room["volume_ceiling_db"] = json!(-20);
        assert!(prepare(saved, "room", &room.to_string(), 2).is_err());
        assert!(prepare(saved, "credentials", "{}", 2).is_err());
    }
}
