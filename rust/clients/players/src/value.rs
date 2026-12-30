//! Borrow only the checked fields needed by a player protocol.
use bounded_json::{Kind, Value};
use json_values::Packet;

#[derive(Default)]
pub(crate) struct Document(Packet);
impl Document {
    pub(crate) fn read(&mut self, data: &[u8]) -> Option<Doc<'_>> {
        self.0.read(data).map(Doc)
    }
    pub(crate) fn erase_bytes(&mut self) {
        self.0.erase_bytes();
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Doc<'a>(pub Value<'a>);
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
