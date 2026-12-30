//! Borrow the bounded public document for one parse. No borrowed values
//! or bytes from a failed edit can become the installed configuration.
use crate::prelude::*;
use puck_policy::documents::{self as doc, Failure, Section, Value, Writer};
pub fn with_value<T>(
    input: &[u8],
    comments: bool,
    f: impl FnOnce(Value<'_>) -> Result<T>,
) -> Result<T> {
    if input.len() > doc::MAX_RECORD {
        return Err("Settings file too large.".into());
    }
    let mut bytes = vec![0; input.len()];
    let mut slots = vec![[0; 4]; bounded_json::slot_capacity(input)];
    let value =
        doc::read(input, comments, &mut bytes, &mut slots).map_err(|e| match e.problem {
            doc::Problem::Duplicate => "Duplicate JSON key in settings.",
            doc::Problem::Depth => "Settings nested too deeply.",
            _ => "Invalid public JSON",
        })?;
    f(value)
}
pub fn inspect<T>(input: &Json, f: impl FnOnce(Value<'_>) -> Result<T>) -> Result<T> {
    with_value(input.to_string().as_bytes(), false, f)
}
/// Return a typed result while the bounded document is borrowed. Only
/// diagnostic text goes through Writer::written on this path.
pub fn resolve<T>(
    input: &Json,
    f: impl FnOnce(&mut Writer<'_>, Value<'_>) -> doc::ResultDoc<T>,
) -> Result<T> {
    validate_document(input.to_string().as_bytes(), f)
}

/// Serialize just the named fields by reference. Expanding one group of
/// settings does not require a second mutable copy of the room.
pub(super) fn resolve_fields<T>(
    input: &Json,
    names: &[&str],
    f: impl FnOnce(&mut Writer<'_>, Value<'_>) -> doc::ResultDoc<T>,
) -> Result<T> {
    use serde::ser::{SerializeMap, Serializer};
    let mut bytes = Vec::new();
    let mut serializer = serde_json::Serializer::new(&mut bytes);
    let mut map = serializer.serialize_map(None).map_err(|e| e.to_string())?;
    for &key in names {
        if let Some(value) = input.get(key) {
            map.serialize_entry(key, value).map_err(|e| e.to_string())?;
        }
    }
    map.end().map_err(|e| e.to_string())?;
    validate_document(&bytes, f)
}

fn validate_document<T>(
    bytes: &[u8],
    f: impl FnOnce(&mut Writer<'_>, Value<'_>) -> doc::ResultDoc<T>,
) -> Result<T> {
    with_value(bytes, false, |value| {
        let mut message = vec![0; 1024];
        let mut writer = Writer::new(&mut message);
        let result = f(&mut writer, value);
        validate(&writer, result)
    })
}

pub fn validate<T>(writer: &Writer<'_>, result: doc::ResultDoc<T>) -> Result<T> {
    result.map_err(|failure| match failure {
        Failure::Length => "Settings file too large.".into(),
        Failure::Capacity => "Settings projection too large.".into(),
        _ if writer.written().is_empty() => "Invalid public JSON".into(),
        _ => String::from_utf8_lossy(writer.written()).into_owned(),
    })
}

pub fn check(part: Section, input: &Json) -> Result<()> {
    let raw = input.to_string();
    if raw.len() > part.limit() {
        return Err("Settings file too large.".into());
    }
    validate_document(raw.as_bytes(), |writer, value| writer.check(part, value))
}
