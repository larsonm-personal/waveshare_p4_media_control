//! Match a receiver input list to the configured scenes for Webmin.
use crate::prelude::*;
use denon_client::{Input, InputInfo};

fn report(item: &InputInfo) -> Json {
    json!({
        "label":item.label,
        "visible":item.visible,
        "hdmi_port":item.hdmi_port
    })
}

/// Two scenes can point at one physical input. Keep matching state outside
/// the report so both scenes see the same receiver data.
pub fn scene_inputs(inputs: &[InputInfo], scenes: &Json, checked: u64) -> Json {
    // Preserve the receiver's last entry for each name and the browser's
    // alphabetical order for unassigned inputs, including unknown models.
    let mut by_name = BTreeMap::new();
    for item in inputs {
        by_name.insert(item.source.as_str(), item);
    }
    let mut reported = [None; Input::ALL.len()];
    let mut used = [false; Input::ALL.len()];
    for (&name, &item) in &by_name {
        if let Some(input) = Input::named(name) {
            reported[input as usize] = Some(item);
        }
    }
    let mut rows = Vec::with_capacity(scenes.entries().len());
    for scene in scenes.entries() {
        let name = scene["input"].text();
        let mut row = json!({ "label": scene["label"], "input": name });
        if let Some(input) = Input::named(name)
            && let Some(item) = reported[input as usize]
        {
            row["reported"] = report(item);
            row["reported"].set("source", item.source.as_str());
            used[input as usize] = true;
        }
        rows.push(row);
    }
    let mut other = Vec::new();
    for (name, info) in by_name {
        if Input::named(name).is_some_and(|input| used[input as usize]) {
            continue;
        }
        let mut item = report(info);
        item.set("source", name);
        other.push(item);
    }
    let mut result = json!({ "checked": checked });
    result["scenes"] = Json::Array(rows);
    result["other"] = Json::Array(other);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_scene_inputs_share_exactly_the_reported_fields() {
        let input = |source: &str, label: &str| InputInfo {
            source: source.to_owned(),
            label: label.to_owned(),
            ..Default::default()
        };
        let inputs = [
            input("Spare", "Other"),
            input("AUX2", "Old label"),
            InputInfo {
                visible: Some(true),
                hdmi_port: Some(4),
                ..input("GAME", "Console")
            },
            input("AUX2", "Dock"),
        ];
        let scenes = json!([
            {"label":"Games", "input":"Game"},
            {"label":"Stream", "input":"game"},
            {"label":"Movies", "input":"Blu-ray"}
        ]);
        let result = scene_inputs(&inputs, &scenes, 57);
        let rows = &result["scenes"];
        assert_eq!(
            rows[0]["reported"],
            json!({"source":"GAME","label":"Console","visible":true,"hdmi_port":4})
        );
        assert_eq!(rows[1]["reported"], rows[0]["reported"]);
        assert_eq!(rows[1]["label"], "Stream");
        assert!(!rows[2].contains("reported"));
        assert_eq!(
            result["other"],
            json!([
                {"source":"AUX2","label":"Dock","visible":null,"hdmi_port":null},
                {"source":"Spare","label":"Other","visible":null,"hdmi_port":null}
            ])
        );
        assert_eq!(result["checked"], 57);
    }
}
