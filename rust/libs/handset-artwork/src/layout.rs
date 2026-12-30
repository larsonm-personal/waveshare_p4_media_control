//! Merge overlapping button rows before trimming empty bands. A visible
//! rocker can span several shorter rows. Report all shifts in source order.
mod emit;
use crate::{Artwork, Button, Error, Placement, Visibility};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::String,
    vec::Vec,
};
use roxmltree::Node;

pub(super) fn arrange(
    root: Node<'_, '_>,
    width: i32,
    height: i32,
    buttons: &[Button<'_>],
    capacity: usize,
) -> Result<Option<Artwork>, Error> {
    let mut plan = Plan {
        width,
        height,
        old_height: height,
        ..Plan::default()
    };
    let mut spans = Vec::with_capacity(buttons.len());
    let mut bottom = 0;
    for button in buttons {
        if button.top < 0 || button.top >= button.bottom || button.bottom > height {
            return Err(Error::Span);
        }
        let visible = button.visibility != Visibility::Hidden;
        if !visible {
            plan.hidden.insert(format!("key-{}", button.id));
        }
        bottom = bottom.max(button.bottom);
        spans.push(Row {
            top: button.top,
            bottom: button.bottom,
            visible,
        });
    }
    if plan.hidden.len() == buttons.len() {
        return Err(Error::Empty);
    }
    plan.fit_footer(root, bottom);
    if plan.hidden.is_empty() && plan.height == height {
        return Ok(None);
    }
    if !plan.hidden.is_empty() {
        plan.collapse(spans);
        plan.height -= plan.removed;
    }

    let mut placements = Vec::with_capacity(buttons.len());
    for button in buttons {
        if button.visibility == Visibility::Hidden {
            placements.push(Placement::Hidden);
            continue;
        }
        let shift = plan.removed_above(button.top);
        if plan.removed > 0 {
            plan.offsets.insert(format!("key-{}", button.id), shift);
        }
        placements.push(Placement::Keep { shift });
    }
    Ok(Some(Artwork {
        svg: plan.draw(root, capacity),
        height: plan.height,
        buttons: placements,
    }))
}

#[derive(Clone, Copy)]
struct Row {
    top: i32,
    bottom: i32,
    visible: bool,
}
#[derive(Default)]
struct Plan {
    bands: Vec<(i32, i32)>,
    removed: i32,
    offsets: BTreeMap<String, i32>,
    footer: BTreeMap<usize, i32>,
    hidden: BTreeSet<String>,
    width: i32,
    height: i32,
    old_height: i32,
}
impl Plan {
    fn removed_above(&self, y: i32) -> i32 {
        self.bands
            .iter()
            .take_while(|(bottom, _)| *bottom <= y)
            .map(|(_, n)| n)
            .sum()
    }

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
    fn fit_footer(&mut self, root: Node<'_, '_>, bottom: i32) {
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
}
