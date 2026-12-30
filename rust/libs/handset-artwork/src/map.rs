//! Optional adapter for JSON button maps. Validate every coordinate
//! before changing either document. Other fields stay with their keys.
use crate::{Artwork, Button, MAX_DIMENSION, Placement, Visibility, compact};
use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use serde_json::Value;

fn coordinate(value: &Value, limit: i32) -> Result<i32, String> {
    value
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .filter(|n| (0..=limit).contains(n))
        .ok_or_else(|| "Invalid drawing coordinate".into())
}

fn tags(key: &Value) -> &[Value] {
    key["tags"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn button(key: &Value, hidden: bool, width: i32, height: i32) -> Result<Button<'_>, String> {
    let id = key["id"].as_str().ok_or("Missing button ID")?;
    let visibility = match (tags(key).is_empty(), hidden) {
        (true, true) => return Err("An untagged key cannot be hidden".into()),
        (true, false) => Visibility::Fixed,
        (false, true) => Visibility::Hidden,
        (false, false) => Visibility::Visible,
    };
    let polygon = key["polygon"].as_array().ok_or("Invalid drawing span")?;
    if polygon.len() < 3 {
        return Err("Invalid drawing span".into());
    }
    let mut top = height;
    let mut bottom = 0;
    for vertex in polygon {
        let Some([x, y]) = vertex.as_array().map(Vec::as_slice) else {
            return Err("Invalid drawing coordinate".into());
        };
        coordinate(x, width)?;
        let y = coordinate(y, height)?;
        top = top.min(y);
        bottom = bottom.max(y);
    }
    Ok(Button {
        id,
        top,
        bottom,
        visibility,
    })
}

fn plan(doc: &Value, svg: &str, selection: &[bool]) -> Result<Option<Artwork>, String> {
    let width = coordinate(&doc["image"]["width"], MAX_DIMENSION)?;
    let height = coordinate(&doc["image"]["height"], MAX_DIMENSION)?;
    let buttons = doc["buttons"].as_array().ok_or("Missing buttons")?;
    if buttons.len() != selection.len() {
        return Err("Mismatched drawing selection".into());
    }
    let mut keys = Vec::with_capacity(buttons.len());
    for (key, &hidden) in buttons.iter().zip(selection) {
        keys.push(button(key, hidden, width, height)?);
    }
    compact(svg, width, height, &keys).map_err(|error| error.to_string())
}

/// Hide a button if one of its tags appears in `hide`. A missing or null
/// tag list selects nothing.
pub fn prepare(doc: &mut Value, svg: &mut String, hide: &Value) -> Result<bool, String> {
    let buttons = doc["buttons"].as_array().ok_or("Missing buttons")?;
    let hide = hide.as_array().map(Vec::as_slice).unwrap_or_default();
    let selection: Vec<_> = buttons
        .iter()
        .map(|key| tags(key).iter().any(|tag| hide.contains(tag)))
        .collect();
    selected_art(doc, svg, &selection)
}

/// A true entry hides the button at that source index. Returns false
/// only when both caller-owned values were already ready for display.
pub fn selected_art(doc: &mut Value, svg: &mut String, selection: &[bool]) -> Result<bool, String> {
    let Some(art) = plan(doc, svg, selection)? else {
        return Ok(false);
    };
    // The plan has checked the entire map and has one placement for each
    // input. Compact the original array without cloning the key metadata.
    let buttons = doc["buttons"]
        .as_array_mut()
        .expect("validated button array");
    let mut edits = art.buttons.into_iter();
    buttons.retain_mut(|key| {
        let Placement::Keep { shift } = edits.next().expect("one placement per button") else {
            return false;
        };
        if shift > 0 {
            let points = key["polygon"].as_array_mut().expect("validated polygon");
            for point in points {
                let y = point[1].as_i64().expect("validated vertex");
                point[1] = Value::from(y - i64::from(shift));
            }
        }
        true
    });
    doc["image"]["height"] = Value::from(art.height);
    *svg = art.svg;
    Ok(true)
}
