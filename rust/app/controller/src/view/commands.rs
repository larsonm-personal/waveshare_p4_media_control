//! A drawing is a flat sequence of positional commands. Both the editable
//! previews and the cached Webmin response share this field order.
use super::{Drawing, FrameView, Point, Presenter, ViewerFrame};
use crate::prelude::{Json, Serialize};
use puck_dial::model::{At, HANDSET_ROLES, Rect};
use puck_panel::picture::{Artwork, Font, Image, Invalid, List, Stroke};
use serde::{Serializer, ser::SerializeSeq};
use std::ffi::CStr;

pub(super) struct Commands<'a>(pub FrameView<'a>);

impl Serialize for Commands<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut output = Output {
            sequence: serializer.serialize_seq(None)?,
            error: None,
        };
        self.0.replay(&mut output);
        match output.error {
            Some(error) => Err(error),
            None => output.sequence.end(),
        }
    }
}

// Drawing also serves LVGL. Its methods are infallible, so keep the
// serializer's first error and stop emitting elements after a failure.
struct Output<S: SerializeSeq> {
    sequence: S,
    error: Option<S::Error>,
}
impl<S: SerializeSeq> Output<S> {
    fn push(&mut self, command: impl Serialize) {
        if self.error.is_none() {
            self.error = self.sequence.serialize_element(&command).err();
        }
    }
}

struct Outline<'a>(&'a [Point]);
impl Serialize for Outline<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(|p| [p.x, p.y]))
    }
}

impl<S: SerializeSeq> Drawing for Output<S> {
    fn rectangle(&mut self, Rect(x, y, w, h): Rect, radius: i32, fill: u32, edge: Option<u32>) {
        self.push((
            "box",
            x,
            y,
            w,
            h,
            radius,
            fill,
            edge.map_or(-1, |c| c as i32),
        ));
    }
    fn arc(&mut self, At(x, y, radius): At, stroke: Stroke) {
        self.push((
            "arc",
            x,
            y,
            radius,
            stroke.thickness,
            stroke.start,
            stroke.end,
            stroke.color,
        ));
    }
    fn thumb(&mut self, Rect(x, y, w, h): Rect, travel: u32, color: u32) {
        self.push(("thumb", x, y, w, h, travel, color));
    }
    fn list(&mut self, At(x, y, w): At, list: List) {
        self.push(("list", x, y, w, list.height, list.position, list.limit));
    }
    fn text(&mut self, At(x, y, w): At, font: Font, line: &CStr, height: i32) {
        self.push((
            "text",
            x,
            y,
            w,
            line.to_str().expect("fitted UTF-8"),
            height,
            font.color,
            font.align as i32 - 1,
            i32::from(font.spacing),
        ));
    }
    fn image(&mut self, At(x, y, w): At, art: Artwork, i: Image, points: &[Point]) {
        let end = (i.first + i.count) as usize;
        let outline = Outline(&points[i.first as usize..end]);
        self.push((
            "handset",
            x,
            y,
            w,
            art.height,
            HANDSET_ROLES[art.slot as usize - 1],
            outline,
            art.color,
            [i.min_x, i.max_x, i.min_y, i.max_y, i.step],
        ));
    }
}

pub fn commands(view: &Presenter) -> Result<Json, Invalid> {
    serde_json::to_value(Commands(view.commands().ok_or(Invalid)?)).map_err(|_| Invalid)
}
pub fn frame_commands(frame: &ViewerFrame) -> Json {
    serde_json::to_value(Commands(frame.commands())).expect("checked frame")
}
