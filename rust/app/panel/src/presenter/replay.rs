//! Replay the same fitted commands to a clipped display or to a viewer.
//! Only the panel gets culling bounds. A viewer needs all rows to scroll
//! independently, and never needs access to the original label text.
use super::{
    Area,
    fonts::Heights,
    frame::{Frame, line},
};
use crate::picture::{Artwork, Element, Font, Image, List, Operation, Stroke};
use puck_dial::{
    model::{At, Rect},
    regions::Point,
};
use std::ffi::CStr;

pub trait Drawing {
    fn clip(&self) -> Option<Area> {
        None
    }
    fn set_clip(&mut self, _clip: Area) {}
    fn rectangle(&mut self, bounds: Rect, radius: i32, fill: u32, edge: Option<u32>);
    fn arc(&mut self, at: At, stroke: Stroke);
    fn text(&mut self, at: At, font: Font, line: &CStr, height: i32);
    fn image(&mut self, at: At, art: Artwork, info: Image, points: &[Point]);
    fn list(&mut self, _at: At, _list: List) {}
    fn thumb(&mut self, bounds: Rect, _travel: u32, color: u32) {
        self.rectangle(bounds, bounds.2 / 2, color, None);
    }
}

/// Borrowed public commands. No local hit targets or untruncated text
/// are exposed to the consumer.
pub struct FrameView<'a> {
    ops: &'a [Operation],
    lines: &'a [u8],
    heights: &'a Heights,
    points: &'a [Point],
    image: Option<&'a Image>,
}

impl Frame {
    pub(super) fn commands(&self) -> FrameView<'_> {
        FrameView {
            ops: &self.data.ops,
            lines: &self.lines,
            heights: &self.heights,
            points: &self.data.points,
            image: self.data.info.first(),
        }
    }

    pub(super) fn replay(&self, target: &mut dyn Drawing, cull: bool) {
        self.commands()
            .draw(target, cull.then_some(self.extents.as_slice()));
    }
}

/// An owned public snapshot. The type can hold neither a panel buffer
/// nor the raw text from which the fitted labels were made.
pub struct ViewerFrame {
    ops: Box<[Operation]>,
    lines: Box<[u8]>,
    heights: Heights,
    points: Box<[Point]>,
    image: Option<Image>,
}

impl ViewerFrame {
    pub(super) fn capture(frame: &Frame) -> Self {
        let view = frame.commands();
        Self {
            ops: view.ops.into(),
            lines: view.lines.into(),
            heights: view.heights.clone(),
            points: view.points.into(),
            image: view.image.copied(),
        }
    }

    pub fn commands(&self) -> FrameView<'_> {
        FrameView {
            ops: &self.ops,
            lines: &self.lines,
            heights: &self.heights,
            points: &self.points,
            image: self.image.as_ref(),
        }
    }
}

impl FrameView<'_> {
    /// Label positions after fitting and anchoring, in viewer order.
    pub fn labels(&self) -> impl Iterator<Item = (At, &str)> {
        self.ops.iter().filter_map(|op| {
            let fitted = line(self.lines, op.label()?);
            let text = fitted.to_str().expect("fitted UTF-8");
            (!text.is_empty()).then_some((op.at(), text))
        })
    }

    pub fn replay(&self, target: &mut dyn Drawing) {
        self.draw(target, None);
    }

    fn draw(&self, target: &mut dyn Drawing, extents: Option<&[Area]>) {
        let parent = target.clip();
        let mut current = parent;
        let mut end = 0;
        let mut index = 0;
        while index < self.ops.len() {
            if index == end
                && end != 0
                && let Some(full) = parent
            {
                target.set_clip(full);
                current = parent;
            }
            let op = self.ops[index];
            let i = index;
            index += 1;
            if let (Some(boxes), Some(clip)) = (extents, current)
                && !matches!(op.element, Element::List(_))
                && !boxes[i].overlaps(clip)
            {
                continue;
            }
            let At(x, y, width) = op.at();
            match op.element {
                Element::Box {
                    height,
                    radius,
                    fill,
                    edge,
                } => {
                    target.rectangle(Rect(x, y, width, height), radius.into(), fill, edge);
                }
                Element::Arc(stroke) => target.arc(op.at(), stroke),
                Element::Thumb {
                    height,
                    travel,
                    color,
                } => {
                    target.thumb(Rect(x, y, width, height), travel, color);
                }
                Element::Text(label) => {
                    let text = line(self.lines, label);
                    if !text.is_empty() {
                        target.text(op.at(), label.style, text, self.heights.get(label.style));
                    }
                }
                Element::Image(art) => {
                    target.image(
                        op.at(),
                        art,
                        *self.image.expect("checked image"),
                        self.points,
                    );
                }
                Element::List(list) => {
                    let Some(mut clip) = parent else {
                        target.list(op.at(), list);
                        continue;
                    };
                    end = index + list.children as usize;
                    clip.y1 = clip.y1.max(y);
                    clip.y2 = clip.y2.min(y + list.height - 1);
                    if clip.y1 > clip.y2 {
                        index = end;
                    } else {
                        current = Some(clip);
                        target.set_clip(clip);
                    }
                }
            }
        }
        if current != parent
            && let Some(full) = parent
        {
            target.set_clip(full);
        }
    }
}
