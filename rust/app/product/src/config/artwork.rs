//! Validate local SVG, then close empty bands in the picture and hit map
//! together. Borrow the XML tree and emit a new string only on a change.
use crate::prelude::*;
use roxmltree::{Document, Node, ParsingOptions};
use std::fmt::Write;

const SVG: &str = "http://www.w3.org/2000/svg";
fn paint(s: &str) -> Result<()> {
    // Only a reference to a local gradient may appear inside url().
    let mut rest = s;
    let mut other = String::new();
    while let Some((before, tail)) = rest.split_once("url(#") {
        other.push_str(before);
        let Some((id, end)) = tail.split_once(')') else {
            return Err("Bad gradient reference".into());
        };
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err("Bad gradient reference".into());
        }
        rest = end;
    }
    other.push_str(rest);
    other.make_ascii_lowercase();
    if other.contains("url(") || other.contains("data:") || other.contains(['@', '\\']) {
        return Err("Expected local paint".into());
    }
    Ok(())
}
fn check<'a>(root: Node<'a, '_>) -> Result<BTreeSet<&'a str>> {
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
            return Err("Unsupported SVG element".into());
        }
        if let Some(id) = node.attribute("id").filter(|id| id.starts_with("key-"))
            && (!keys.insert(id)
                || node
                    .ancestors()
                    .skip(1)
                    .any(|p| p.attribute("id").is_some_and(|s| s.starts_with("key-"))))
        {
            return Err("Duplicate or nested SVG key".into());
        }
        for attr in node.attributes() {
            let k = attr.name().to_ascii_lowercase();
            if attr.namespace().is_some()
                || k.starts_with("on")
                || k.ends_with("href")
                || k == "xmlns"
            {
                return Err("Unexpected SVG attribute".into());
            }
            paint(attr.value())?;
        }
        if name.name() == "style" {
            if node.first_element_child().is_some() {
                return Err("Expected CSS text".into());
            }
            let css: String = node
                .children()
                .filter(Node::is_text)
                .filter_map(|c| c.text())
                .collect();
            paint(&css)?;
        }
    }
    Ok(keys)
}

#[derive(Clone, Copy)]
struct Row {
    top: i32,
    bottom: i32,
    visible: bool,
}
#[derive(Default)]
struct Change {
    bands: Vec<(i32, i32)>,
    removed: i32,
    offsets: BTreeMap<String, i32>,
    footer: BTreeMap<usize, i32>,
    hidden: BTreeSet<String>,
    width: i32,
    height: i32,
    old_height: i32,
}
impl Change {
    // A spanning rocker keeps all the shorter rows that overlap it.
    fn collapse(&mut self, mut spans: Vec<Row>) {
        spans.sort_unstable_by_key(|s| s.top);
        let mut rows = Vec::<Row>::new();
        for row in spans {
            if let Some(last) = rows.last_mut()
                && row.top < last.bottom
            {
                last.bottom = last.bottom.max(row.bottom);
                last.visible |= row.visible;
            } else {
                rows.push(row);
            }
        }
        let mut i = 0;
        while i < rows.len() {
            if rows[i].visible {
                i += 1;
                continue;
            }
            let first = i;
            while i < rows.len() && !rows[i].visible {
                i += 1;
            }
            let top = rows[first].top;
            let bottom = rows[i - 1].bottom;
            let above = first.checked_sub(1).map(|j| top - rows[j].bottom);
            let below = rows.get(i).map(|r| r.top - bottom);
            let trim = above.into_iter().chain(below).min().unwrap_or(0);
            self.bands.push((bottom, bottom - top + trim));
            self.removed += bottom - top + trim;
        }
    }
    // Plain one-line text can be fitted. Keep custom logos, transforms and
    // lines sharing a baseline exactly where the author placed them.
    fn fit(&mut self, root: Node<'_, '_>, bottom: i32) {
        let groups = || root.children().filter(|n| n.has_tag_name("g"));
        if !groups().any(|n| n.attribute("id") == Some("case")) {
            return;
        }
        let Some(footer) = groups().find(|n| n.attribute("id") == Some("footer")) else {
            return;
        };
        if footer.has_attribute("transform") {
            return;
        }
        let gap = (self.width / 40).max(1);
        let mut previous = bottom;
        let mut cursor = bottom + 3 * gap;
        let mut lines = BTreeMap::new();
        for line in footer.children().filter(Node::is_element) {
            if !line.has_tag_name("text")
                || line.first_element_child().is_some()
                || ["transform", "dy", "rotate"]
                    .iter()
                    .any(|&k| line.has_attribute(k))
            {
                return;
            }
            let units = |key: &str| {
                line.attribute(key)
                    .filter(|s| s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0)
            };
            let y = units("y");
            let size = units("font-size");
            let baseline = cursor + size;
            if size == 0 || y <= previous || baseline > y {
                return;
            }
            lines.insert(line.id().get_usize(), baseline);
            cursor = baseline + (size + 4) / 5 + gap;
            previous = y;
        }
        let fitted = cursor + 3 * gap;
        if fitted < self.height && !lines.is_empty() {
            self.height = fitted;
            self.footer = lines;
        }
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
            match a.name() {
                "height" if root => attribute(out, "height", &self.height.to_string()),
                "viewBox" if root => attribute(
                    out,
                    "viewBox",
                    &format!("0 0 {} {}", self.width, self.height),
                ),
                "transform" if transform.is_some() => {}
                "y" if y.is_some() => attribute(out, "y", y.as_deref().unwrap()),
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
        write!(out, "</{tag}>").unwrap();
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
fn unit(n: &Json) -> Result<i32> {
    n.as_i64()
        .filter(|v| (0..=8192).contains(v))
        .map(|n| n as i32)
        .ok_or("Invalid drawing coordinate".into())
}
pub fn prepare(doc: &mut Json, svg: &mut String, hide: &Json) -> Result<bool> {
    let selected: Vec<_> = doc["buttons"]
        .entries()
        .iter()
        .map(|key| {
            key["tags"]
                .entries()
                .iter()
                .any(|t| hide.entries().contains(t))
        })
        .collect();
    selected_art(doc, svg, &selected)
}
pub fn selected_art(doc: &mut Json, svg: &mut String, selection: &[bool]) -> Result<bool> {
    let width = unit(&doc["image"]["width"])?;
    let height = unit(&doc["image"]["height"])?;
    if svg.contains('\0') || svg.contains("<!DOCTYPE") || svg.contains("<?xml-stylesheet") {
        return Err("Invalid SVG".into());
    }
    let xml = Document::parse_with_options(
        svg,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 32768,
            ..Default::default()
        },
    )
    .map_err(|_| "Invalid SVG")?;
    let root = xml.root_element();
    if !root.has_tag_name((SVG, "svg"))
        || root.attribute("width") != Some(width.to_string().as_str())
        || root.attribute("height") != Some(height.to_string().as_str())
        || root.attribute("viewBox") != Some(format!("0 0 {width} {height}").as_str())
    {
        return Err("SVG dimensions do not match".into());
    }
    let keys = check(root)?;
    let buttons = doc["buttons"].as_array_mut().ok_or("Missing buttons")?;
    if buttons.len() != selection.len() {
        return Err("Mismatched drawing selection".into());
    }
    let mut change = Change {
        width,
        height,
        old_height: height,
        ..Default::default()
    };
    let mut spans = Vec::with_capacity(buttons.len());
    for (key, &hidden) in buttons.iter().zip(selection) {
        let id = format!("key-{}", key["id"].text());
        if key["tags"].entries().is_empty() {
            if hidden {
                return Err("An untagged key cannot be hidden".into());
            }
        } else if !keys.contains(id.as_str()) {
            return Err(format!("Missing SVG artwork for {id}"));
        }
        if hidden {
            change.hidden.insert(id);
        }
        let mut span = Row {
            top: 8192,
            bottom: 0,
            visible: !hidden,
        };
        for point in key["polygon"].entries() {
            let y = unit(&point[1])?;
            span.top = span.top.min(y);
            span.bottom = span.bottom.max(y);
        }
        if span.top >= span.bottom || span.bottom > height {
            return Err("Invalid drawing span".into());
        }
        spans.push(span);
    }
    if change.hidden.len() >= buttons.len() {
        return Err("Keep at least one button visible".into());
    }
    change.fit(
        root,
        spans.iter().map(|s| s.bottom).max().unwrap_or_default(),
    );
    if change.hidden.is_empty() && height == change.height {
        return Ok(false);
    }
    if !change.hidden.is_empty() {
        change.collapse(spans);
        buttons.retain(|k| !change.hidden.contains(&format!("key-{}", k["id"].text())));
    }
    change.height -= change.removed;
    if change.removed > 0 {
        for k in buttons {
            let y = k["polygon"][0][1].as_i64().unwrap() as i32;
            let shift: i32 = change
                .bands
                .iter()
                .filter(|(bottom, _)| *bottom <= y)
                .map(|(_, n)| n)
                .sum();
            change
                .offsets
                .insert(format!("key-{}", k["id"].text()), shift);
            for xy in k["polygon"].as_array_mut().unwrap() {
                xy[1] = Json::from(xy[1].as_i64().unwrap() - i64::from(shift));
            }
        }
    }
    doc["image"].set("height", change.height);
    let mut out = String::with_capacity(svg.len());
    change.emit(root, &mut out, 0, height != change.height);
    *svg = out;
    Ok(true)
}
