//! Only unambiguous, bounded single-root replies enter the receiver model.
use roxmltree as xml;

pub struct Document<'a>(xml::Document<'a>);
#[derive(Clone, Copy)]
pub struct Node<'a>(xml::Node<'a, 'a>);

impl<'a> Document<'a> {
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        let text = std::str::from_utf8(data).ok()?;
        if text.contains('\0') || text.contains("<!DOCTYPE") {
            return None;
        }
        let options = xml::ParsingOptions {
            allow_dtd: false,
            nodes_limit: 32768,
            ..Default::default()
        };
        xml::Document::parse_with_options(text, options)
            .ok()
            .map(Self)
    }
    pub fn root(&self, name: &str) -> Option<Node<'_>> {
        let n = Node(self.0.root_element());
        (n.name() == name).then_some(n)
    }
}

impl<'a> Node<'a> {
    pub fn name(self) -> &'a str {
        self.0.tag_name().name()
    }
    pub fn text(self) -> &'a str {
        // A prefix before a child element, comment or processing instruction
        // is not a complete value. Do not accept a partial model or level.
        let mut parts = self.0.children();
        match (parts.next(), parts.next()) {
            (Some(text), None) if text.is_text() => text.text().unwrap_or_default(),
            _ => "",
        }
    }
    pub fn attr(self, key: &str) -> Option<&'a str> {
        self.0.attribute(key)
    }
    pub fn children(self) -> impl Iterator<Item = Self> {
        self.0.children().filter(|v| v.is_element()).map(Node)
    }
    pub fn named(self, name: &str) -> impl Iterator<Item = Self> {
        self.children().filter(move |v| v.name() == name)
    }
    pub fn child(self, name: &str) -> Option<Self> {
        let mut items = self.named(name);
        let first = items.next()?;
        items.next().is_none().then_some(first)
    }
}
