//! Compact drawing records shared by the panel and browser projections.
//! Coordinates are in pixels from the upper left. For arcs the width is
//! the outer radius. For text it is the maximum allowed span.
pub use crate::pages::{Align, Font};
use puck_dial::model::At;
use std::num::NonZeroU16;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Label {
    pub style: Font,
    /// Index into the associated byte buffer. Fitting relocates this
    /// to the terminated string in the fitted buffer.
    pub offset: u32,
    /// Length of the original UTF-8, before fitting or elision.
    pub bytes: u16,
    /// Backward distance within this row. Both projections keep whole rows.
    pub follows: Option<NonZeroU16>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct List {
    pub height: i32,
    pub position: u32,
    pub limit: u32,
    pub children: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stroke {
    pub thickness: i32,
    pub start: i32,
    pub end: i32,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Artwork {
    pub height: i32,
    pub slot: u32,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    Box {
        height: i32,
        radius: u16,
        fill: u32,
        edge: Option<u32>,
    },
    Arc(Stroke),
    Text(Label),
    Image(Artwork),
    Thumb {
        height: i32,
        travel: u32,
        color: u32,
    },
    List(List),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    pub x: i32,
    pub y: i32,
    pub width: u16,
    /// Source-only, one-based row. Zero outside lists and after projection.
    pub row: u16,
    pub element: Element,
}

impl Label {
    pub fn raw_range(self) -> std::ops::Range<usize> {
        let start = self.offset as usize;
        start..start + self.bytes as usize
    }
}

impl Operation {
    pub fn at(self) -> At {
        At(self.x, self.y, i32::from(self.width))
    }

    pub fn label(self) -> Option<Label> {
        match self.element {
            Element::Text(label) => Some(label),
            _ => None,
        }
    }
}

impl Default for Operation {
    fn default() -> Self {
        // An empty slot has zero width and fails picture validation.
        Self {
            x: 0,
            y: 0,
            width: 0,
            row: 0,
            element: Element::Text(Label::default()),
        }
    }
}

// A full list may use 1024 records in each of several reusable buffers.
const _: () = assert!(size_of::<Operation>() <= 32);
