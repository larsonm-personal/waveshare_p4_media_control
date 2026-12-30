//! Convert validated packet or settings data to owned values. The owner
//! chooses the buffer lifetime, token budget and comment policy.
#![forbid(unsafe_code)]
#[cfg(feature = "packet")]
mod packet;
use bounded_json::{Kind, Value};
#[cfg(feature = "packet")]
pub use packet::Packet;
pub use serde_json::{Value as Json, json};

/// Move a string out of a document so the caller can wipe its buffer
/// on drop. This deliberately leaves a null field in the input document.
#[cfg(feature = "secrets")]
pub fn take_field(data: &mut Json, name: &str) -> Option<zeroize::Zeroizing<String>> {
    match data.get_mut(name)?.take() {
        Json::String(text) => Some(zeroize::Zeroizing::new(text)),
        _ => None,
    }
}

/// Own a previously validated tree without serializing and reparsing its
/// containers. The reader has already enforced MAX_DEPTH and unique keys.
pub fn owned(value: Value<'_>) -> Option<Json> {
    Some(match value.kind() {
        Kind::Null => Json::Null,
        Kind::True => Json::Bool(true),
        Kind::False => Json::Bool(false),
        Kind::String => Json::String(value.text()?.into()),
        Kind::Number => {
            let text = value.number()?;
            // Coordinates require integer syntax. Serde otherwise reads
            // integer -0 as a float. Leave -0.0 and exponents as floats.
            if text == "-0" {
                Json::from(0)
            } else {
                Json::Number(text.parse().ok()?)
            }
        }
        Kind::Array => {
            let mut items = Vec::with_capacity(value.count());
            for item in value.elements() {
                items.push(owned(item)?);
            }
            Json::Array(items)
        }
        Kind::Object => {
            let mut fields = serde_json::Map::new();
            for (key, item) in value.members() {
                fields.insert(key.into(), owned(item)?);
            }
            Json::Object(fields)
        }
    })
}

/// Defaults for optional remote fields. Required fields are read with
/// Value::as_* so a missing field cannot accidentally authorize an action.
pub trait JsonExt: Sized {
    fn object() -> Self;
    fn array() -> Self;
    fn parse(data: impl AsRef<[u8]>) -> Option<Self>;
    fn text(&self) -> &str;
    fn string(&self) -> String {
        self.text().into()
    }
    fn enabled(&self) -> bool;
    fn set(&mut self, name: &str, value: impl Into<Self>);
    fn contains(&self, k: &str) -> bool;
    fn entries(&self) -> &[Self];
    fn fields(&self) -> impl Iterator<Item = (&str, &Self)>;
    fn pretty(&self) -> String;
}
impl JsonExt for Json {
    fn object() -> Self {
        Json::Object(Default::default())
    }
    fn array() -> Self {
        Json::Array(Vec::new())
    }
    fn parse(data: impl AsRef<[u8]>) -> Option<Self> {
        serde_json::from_slice(data.as_ref()).ok()
    }
    fn text(&self) -> &str {
        self.as_str().unwrap_or_default()
    }
    fn enabled(&self) -> bool {
        self.as_bool() == Some(true)
    }
    fn set(&mut self, name: &str, value: impl Into<Self>) {
        self[name] = value.into();
    }
    fn contains(&self, k: &str) -> bool {
        self.get(k).is_some()
    }
    fn entries(&self) -> &[Self] {
        self.as_array().map(Vec::as_slice).unwrap_or(&[])
    }
    fn fields(&self) -> impl Iterator<Item = (&str, &Self)> {
        self.as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.as_str(), v))
    }
    fn pretty(&self) -> String {
        format!("{self:#}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn convert(raw: &[u8]) -> Option<Json> {
        let mut bytes = vec![0; raw.len()];
        let mut slots = vec![[0; 4]; bounded_json::slot_capacity(raw)];
        owned(bounded_json::parse(raw, &mut bytes, &mut slots, Default::default()).ok()?)
    }

    #[test]
    fn own_values_only_after_the_bounded_reader_accepts_them() {
        let doc = convert(br#"{"points":[-0,-0.0,1e0],"ok":true,"name":"\u0041"}"#).unwrap();
        assert_eq!(doc["points"][0].as_i64(), Some(0));
        assert!(doc["points"][1].is_f64() && doc["points"][2].is_f64());
        assert_eq!(doc["name"].text(), "A");
        assert!(doc["ok"].enabled() && !doc["missing"].enabled());
        assert!(convert(br#"{"id":1,"\u0069d":2}"#).is_none());
        assert!(convert(b"[1e999]").is_none());
    }
}
