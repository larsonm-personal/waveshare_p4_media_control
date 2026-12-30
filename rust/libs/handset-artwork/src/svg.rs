//! Only the supported local SVG subset is accepted. Do not resolve
//! external resources, DTDs, script handlers or remote paint.
use crate::{Button, Error, MAX_DIMENSION, Visibility};
use alloc::{
    collections::BTreeSet,
    format,
    string::{String, ToString},
};
use roxmltree::{Document, Node, ParsingOptions};

pub(crate) const SVG: &str = "http://www.w3.org/2000/svg";

pub(super) fn parse(svg: &str, width: i32, height: i32) -> Result<Document<'_>, Error> {
    if svg.contains('\0') || svg.contains("<!DOCTYPE") || svg.contains("<?xml-stylesheet") {
        return Err(Error::InvalidSvg);
    }
    let xml = Document::parse_with_options(
        svg,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 32768,
            ..Default::default()
        },
    )
    .map_err(|_| Error::InvalidSvg)?;
    let root = xml.root_element();
    if !(1..=MAX_DIMENSION).contains(&width)
        || !(1..=MAX_DIMENSION).contains(&height)
        || !root.has_tag_name((SVG, "svg"))
        || root.attribute("width") != Some(width.to_string().as_str())
        || root.attribute("height") != Some(height.to_string().as_str())
        || root.attribute("viewBox") != Some(format!("0 0 {width} {height}").as_str())
    {
        return Err(Error::Dimensions);
    }
    Ok(xml)
}

fn paint(s: &str) -> Result<(), Error> {
    // Only a reference to a local gradient may appear inside url().
    let mut rest = s;
    let mut other = String::new();
    while let Some((before, tail)) = rest.split_once("url(#") {
        other.push_str(before);
        let Some((id, end)) = tail.split_once(')') else {
            return Err(Error::Gradient);
        };
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(Error::Gradient);
        }
        rest = end;
    }
    other.push_str(rest);
    other.make_ascii_lowercase();
    if other.contains("url(") || other.contains("data:") || other.contains(['@', '\\']) {
        return Err(Error::Paint);
    }
    Ok(())
}
pub(super) fn check_keys(root: Node<'_, '_>, buttons: &[Button<'_>]) -> Result<(), Error> {
    let mut keys = BTreeSet::new();
    for node in root.descendants().filter(Node::is_element) {
        let name = node.tag_name();
        if node.ancestors().count() > 21
            || name.namespace() != Some(SVG)
            || node
                .namespaces()
                .any(|n| n.name().is_some() || n.uri() != SVG)
            || !matches!(
                name.name(),
                "svg"
                    | "title"
                    | "desc"
                    | "defs"
                    | "style"
                    | "g"
                    | "path"
                    | "polygon"
                    | "polyline"
                    | "rect"
                    | "circle"
                    | "ellipse"
                    | "line"
                    | "text"
                    | "tspan"
                    | "linearGradient"
                    | "radialGradient"
                    | "stop"
            )
        {
            return Err(Error::Element);
        }
        if let Some(id) = node.attribute("id").filter(|id| id.starts_with("key-"))
            && (!keys.insert(id)
                || node
                    .ancestors()
                    .skip(1)
                    .any(|p| p.attribute("id").is_some_and(|s| s.starts_with("key-"))))
        {
            return Err(Error::Key);
        }
        for attr in node.attributes() {
            let k = attr.name().to_ascii_lowercase();
            if attr.namespace().is_some()
                || k.starts_with("on")
                || k.ends_with("href")
                || k == "xmlns"
            {
                return Err(Error::Attribute);
            }
            paint(attr.value())?;
        }
        if name.name() == "style" {
            if node.first_element_child().is_some() {
                return Err(Error::Style);
            }
            let css: String = node
                .children()
                .filter(Node::is_text)
                .filter_map(|c| c.text())
                .collect();
            paint(&css)?;
        }
    }
    let mut seen = BTreeSet::new();
    for button in buttons {
        if button.id.is_empty() || !seen.insert(button.id) {
            return Err(Error::ButtonId);
        }
        if button.visibility != Visibility::Fixed
            && !keys.contains(format!("key-{}", button.id).as_str())
        {
            return Err(Error::MissingKey(button.id.into()));
        }
    }
    Ok(())
}
