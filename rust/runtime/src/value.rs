//! Shared owned values use serde_json. Only the packet readers and
//! comment-bearing configuration path need the bounded token view.
use bounded_json::{Kind, Value};
pub use serde_json::{Value as Json, json};

#[macro_export]
macro_rules! obj {
    () => { $crate::value::Json::Object(Default::default()) };
    ($($key:expr => $value:expr),+ $(,)?)=>{{
        let mut value=$crate::value::Json::Object(Default::default());
        $(value[$key]=$crate::value::json!($value);)+
        value
    }};
}

/// Temporary borrowed view. The reader enforces UTF-8, structure, duplicate
/// keys and depth before callers consume a key or store any persistent data.
#[derive(Clone, Copy)]
pub struct Doc<'a>(pub Value<'a>);
impl<'a> player_wire::Json<'a> for Doc<'a> {
    fn object(self) -> bool {
        self.0.kind() == Kind::Object
    }
    fn array(self) -> bool {
        self.0.kind() == Kind::Array
    }
    fn get(self, k: &str) -> Option<Self> {
        self.0.get(k).map(Doc)
    }
    fn items(self) -> impl Iterator<Item = Self> {
        self.0.elements().map(Doc)
    }
    fn text(self) -> Option<&'a str> {
        self.0.text()
    }
    fn number(self) -> Option<&'a str> {
        self.0.number()
    }
    fn boolean(self) -> Option<bool> {
        self.0.as_bool()
    }
}
impl<'a> home_observer::Object<'a> for Doc<'a> {
    fn object(self, key: &str) -> Result<Option<Self>, home_observer::Failure> {
        match self.0.get(key) {
            None => Ok(None),
            Some(v) if v.kind() == Kind::Object => Ok(Some(Doc(v))),
            _ => Err(home_observer::Failure::Invalid),
        }
    }
    fn text(self, key: &str) -> Option<&'a str> {
        self.0.get(key)?.text()
    }
    fn number(self, key: &str) -> Option<f64> {
        self.0.get(key)?.real()
    }
    fn boolean(self, key: &str) -> Option<bool> {
        self.0.get(key)?.as_bool()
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

#[derive(Default)]
pub struct Document {
    bytes: Vec<u8>,
    slots: Vec<bounded_json::Slot>,
}
impl Document {
    pub fn read(&mut self, input: &[u8]) -> Option<Doc<'_>> {
        self.read_with(input, false)
    }
    pub fn read_with(&mut self, input: &[u8], comments: bool) -> Option<Doc<'_>> {
        let length = input.len();
        if length == 0 || length > 4 * 1024 * 1024 {
            return None;
        }
        let slots = 1 + input
            .iter()
            .filter(|b| matches!(b, b'{' | b'[' | b',' | b':'))
            .count();
        let slots = slots.min(length / 2 + 1);
        self.bytes
            .try_reserve(length.saturating_sub(self.bytes.len()))
            .ok()?;
        self.slots
            .try_reserve(slots.saturating_sub(self.slots.len()))
            .ok()?;
        self.bytes.resize(length, 0);
        self.slots.resize(slots, [0; 4]);
        bounded_json::parse(
            input,
            &mut self.bytes,
            &mut self.slots,
            bounded_json::Options {
                comments,
                max_depth: bounded_json::MAX_DEPTH,
            },
        )
        .ok()
        .map(Doc)
    }
}

/// Defaults for optional remote fields. Required fields are read with
/// Value::as_* so a missing field cannot accidentally authorize an action.
pub trait JsonExt: Sized {
    fn object() -> Self;
    fn array() -> Self;
    fn parse(data: impl AsRef<[u8]>) -> Option<Self>;
    fn config(data: impl AsRef<[u8]>) -> Option<Self>;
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
    fn config(data: impl AsRef<[u8]>) -> Option<Self> {
        owned(Document::default().read_with(data.as_ref(), true)?.0)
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
