//! Apply a finished plan to the validated DOM. Shared definitions and
//! the outline keep their own coordinate systems.
use super::Plan;
use crate::svg::SVG;
use alloc::{
    format,
    string::{String, ToString},
};
use core::{fmt::Write, mem};
use roxmltree::Node;

impl Plan {
    pub(super) fn draw(&self, root: Node<'_, '_>, capacity: usize) -> String {
        let mut out = String::with_capacity(capacity);
        self.emit(root, &mut out, 0, self.old_height != self.height);
        out
    }

    fn emit(&self, node: Node<'_, '_>, out: &mut String, mut shift: i32, mut move_children: bool) {
        let tag = node.tag_name().name();
        let mut transform = None;
        let mut y = None;
        let root = node.parent().is_some_and(|n| n.is_root());
        if move_children && !root {
            let id = node.attribute("id").unwrap_or("");
            if matches!(tag, "defs" | "style" | "title" | "desc") {
                move_children = false;
            } else if id == "case" {
                transform = Some(format!(
                    "scale(1 {:.6})",
                    self.height as f64 / self.old_height as f64
                ));
                move_children = false;
            } else {
                if id == "footer" {
                    shift = self.removed;
                } else if let Some(&offset) = self.offsets.get(id) {
                    shift = offset;
                }
                if tag != "g" {
                    move_children = false;
                    if tag == "text"
                        && let Some(raw) = node.attribute("y")
                    {
                        if let Some(baseline) = self.footer.get(&node.id().get_usize()) {
                            y = Some((baseline - shift).to_string());
                        } else if shift != 0 {
                            y = Some(
                                (raw.parse::<f64>().unwrap_or_default() - shift as f64).to_string(),
                            );
                        }
                    } else if shift != 0 {
                        transform = Some(format!("translate(0 -{shift})"));
                    }
                }
            }
        }
        out.push('<');
        out.push_str(tag);
        if root {
            attribute(out, "xmlns", SVG);
        }
        for a in node.attributes() {
            match (a.name(), y.as_deref()) {
                ("height", _) if root => attribute(out, "height", &self.height.to_string()),
                ("viewBox", _) if root => attribute(
                    out,
                    "viewBox",
                    &format!("0 0 {} {}", self.width, self.height),
                ),
                ("transform", _) if transform.is_some() => {}
                ("y", Some(value)) => attribute(out, "y", value),
                _ => attribute(out, a.name(), a.value()),
            }
        }
        if let Some(mut t) = transform {
            if let Some(original) = node.attribute("transform") {
                t.push(' ');
                t.push_str(original);
            }
            attribute(out, "transform", &t);
        }
        if !node.has_children() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        let mut caption = false;
        for child in node.children() {
            if child.is_text() {
                let s = child.text().unwrap_or_default();
                if !s.trim().is_empty() || matches!(tag, "text" | "tspan" | "style") {
                    escape(out, s, false);
                }
            } else if child.is_element() {
                if mem::take(&mut caption) && child.has_tag_name("text") {
                    continue;
                }
                if child
                    .attribute("id")
                    .is_some_and(|id| self.hidden.contains(id))
                {
                    caption = child.has_tag_name("polygon");
                    continue;
                }
                self.emit(child, out, shift, move_children);
            }
        }
        write!(out, "</{tag}>").expect("write to string");
    }
}
fn escape(out: &mut String, s: &str, attr: bool) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            '\r' => out.push_str("&#13;"),
            '\n' if attr => out.push_str("&#10;"),
            '\t' if attr => out.push_str("&#9;"),
            c => out.push(c),
        }
    }
}
fn attribute(out: &mut String, key: &str, value: &str) {
    out.push(' ');
    out.push_str(key);
    out.push_str("=\"");
    escape(out, value, true);
    out.push('"');
}
