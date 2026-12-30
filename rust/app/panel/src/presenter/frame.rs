//! Resolve raw label spans into fitted strings while the font library
//! is available. Raw text stays with the local frame for the next diff.
use super::{Area, Fitter, Fonts, fonts::Heights};
use crate::picture::{Element, Label, Operation};
use crate::storage::Storage;
use puck_dial::model::{At, DIAMETER};
use std::ffi::CStr;

#[derive(Default)]
pub(super) struct Frame {
    pub(super) data: Storage,
    pub(super) extents: Vec<Area>,
    pub(super) lines: Vec<u8>,
    pub(super) heights: Heights,
}

fn extent(op: Operation, fonts: &dyn Fonts, heights: &Heights) -> Area {
    let At(x, y, width) = op.at();
    match op.element {
        Element::Arc(stroke) => fonts.arc_bounds(op.at(), stroke).grow(3),
        Element::Text(label) => {
            let h = heights.get(label.style);
            Area::rect(x - width / 2, y - h / 2, width, h).grow(3)
        }
        Element::List(list) => Area::rect(0, y, DIAMETER, list.height),
        Element::Image(_) => Area::FULL,
        Element::Box { height, .. } | Element::Thumb { height, .. } => {
            Area::rect(x, y, width, height)
        }
    }
}

pub(super) fn line(lines: &[u8], label: Label) -> &CStr {
    CStr::from_bytes_until_nul(&lines[label.offset as usize..]).expect("fitted line")
}

impl Frame {
    pub(super) fn capacity_bytes(&self) -> usize {
        self.data.reserved() + self.extents.capacity() * size_of::<Area>() + self.lines.capacity()
    }

    fn anchor_labels(&mut self, fonts: &dyn Fonts, fitter: &mut Fitter) {
        // Resolve against original text before any offset is relocated.
        for i in 0..self.data.ops.len() {
            let Some(back) = self.data.ops[i].label().and_then(|label| label.follows) else {
                continue;
            };
            let anchor = self.data.ops[i - usize::from(back.get())]
                .label()
                .expect("checked label anchor");
            let width = fitter.measure(fonts, anchor.style, self.data.raw(anchor));
            self.data.ops[i].x += width / 2;
        }
    }

    /// The panel compares to its previous frame for damage tracking.
    /// A newly fitted viewer needs neither damage bounds nor prior text.
    pub(super) fn resolve(
        &mut self,
        prior_panel: Option<&Frame>,
        fonts: &dyn Fonts,
        fitter: &mut Fitter,
    ) -> usize {
        self.anchor_labels(fonts, fitter);
        self.extents.clear();
        self.lines.clear();
        self.heights = Heights::default();
        if prior_panel.is_some() {
            self.extents.reserve(self.data.ops.len());
        }

        let mut has_list = false;
        let mut fits = 0;
        let mut previous_offset = 0;
        for (i, op) in self.data.ops.iter_mut().enumerate() {
            // The prior frame now indexes fitted lines. Its original spans
            // are still contiguous, even when a label became a shape.
            let previous = prior_panel.and_then(|frame| {
                let old = frame.data.ops.get(i)?;
                let label = old.label()?;
                let start = previous_offset;
                previous_offset += usize::from(label.bytes);
                let raw = &frame.data.text[start..previous_offset];
                Some((frame, old.width, label, raw))
            });
            if let Element::Text(label) = &mut op.element {
                let font = label.style;
                self.heights.measure(fonts, font);
                let raw = &self.data.text[label.raw_range()];
                label.offset = self.lines.len() as u32;
                if let Some((frame, width, old, text)) = previous
                    && width == op.width
                    && old.style.pixels == font.pixels
                    && old.style.spacing == font.spacing
                    && text == raw
                {
                    self.lines
                        .extend_from_slice(line(&frame.lines, old).to_bytes());
                } else if !raw.is_empty() {
                    let text = std::str::from_utf8(raw).expect("validated UTF-8");
                    let fitted = fitter.fit(
                        fonts,
                        text,
                        op.width.into(),
                        font.pixels.into(),
                        font.spacing.into(),
                    );
                    self.lines.extend_from_slice(fitted.to_bytes());
                    fits += 1;
                }
                self.lines.push(0);
            }
            if prior_panel.is_some() {
                has_list |= matches!(op.element, Element::List(_));
                self.extents.push(extent(*op, fonts, &self.heights));
            }
        }
        if has_list {
            self.clip_lists();
        }
        fits
    }

    // A list only clips its children vertically. Its own rectangle paints
    // nothing. Use the visible parts of the children for damage, including
    // the space vacated when a row scrolls past either edge. Keep the
    // aggregate on the header for changes to the clip or child count.
    fn clip_lists(&mut self) {
        for (i, op) in self.data.ops.iter().enumerate() {
            let Element::List(list) = op.element else {
                continue;
            };
            let window = self.extents[i];
            let start = i + 1;
            let children = &mut self.extents[start..start + list.children as usize];
            let mut visible: Option<Area> = None;
            for area in children {
                *area = area.intersect(window);
                if !area.is_empty() {
                    visible = Some(match visible {
                        Some(bounds) => bounds.union(*area),
                        None => *area,
                    });
                }
            }
            self.extents[i] = visible.unwrap_or(Area::rect(0, 0, 0, 0));
        }
    }

    /// A scroll may move and recolor other elements without changing any
    /// label metrics. Validate the whole sequence before reusing offsets.
    pub(super) fn reuse_labels(&self, next: &mut Storage) -> bool {
        if self.lines.is_empty() || self.data.text != next.text {
            return false;
        }
        let mut previous = self
            .data
            .ops
            .iter()
            .filter_map(|op| Some((op.width, op.label()?)));
        for op in &next.ops {
            let Some(label) = op.label() else { continue };
            let Some((width, old)) = previous.next() else {
                return false;
            };
            if label.follows.is_some()
                || width != op.width
                || label.bytes != old.bytes
                || label.style.pixels != old.style.pixels
                || label.style.spacing != old.style.spacing
            {
                return false;
            }
        }
        if previous.next().is_some() {
            return false;
        }

        let old = self.data.ops.iter().filter_map(|op| op.label());
        let labels = next.ops.iter_mut().filter_map(|op| match &mut op.element {
            Element::Text(label) => Some(label),
            _ => None,
        });
        for (label, previous) in labels.zip(old) {
            label.offset = previous.offset;
        }
        true
    }

    pub(super) fn same_at(&self, other: &Self, index: usize) -> bool {
        let (Some(a), Some(b)) = (self.data.ops.get(index), other.data.ops.get(index)) else {
            return false;
        };
        match (a.element, b.element) {
            (Element::Text(old), Element::Text(new)) => {
                a.at() == b.at()
                    && old.style == new.style
                    && line(&self.lines, old) == line(&other.lines, new)
            }
            (Element::Image(_), _) => false,
            _ => a == b,
        }
    }
}
